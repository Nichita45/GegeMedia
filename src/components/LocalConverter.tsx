import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  cancelConversion,
  convertLocalFile,
  inspectLocalFile,
  isTauriEnvironment,
  onLocalConversionProgress,
  openOutputFolder,
} from "../api/tauri";
import type {
  ConversionProgressEvent,
  LocalConvertResult,
  LocalFileInfo,
} from "../types/converter";
import {
  ALL_LOCAL_EXTENSIONS,
  AUDIO_EXTS,
  IMAGE_EXTS,
  VIDEO_INPUT_EXTS,
  categoryLabel,
  formatFileSize,
  getTargetFormats,
  isAudioExtension,
  isLossyImageTarget,
  localOutputDirPreview,
} from "../utils/localMedia";
import { extractErrorMessage } from "../utils/youtubeUrl";
import { ProgressConsole } from "./ProgressConsole";

type LocalPhase = "idle" | "converting" | "done" | "error";

interface LocalConverterProps {
  active: boolean;
  ffmpegReady: boolean;
  baseOutputDir: string;
}

export function LocalConverter({
  active,
  ffmpegReady,
  baseOutputDir,
}: LocalConverterProps) {
  const [fileInfo, setFileInfo] = useState<LocalFileInfo | null>(null);
  const [targetFormat, setTargetFormat] = useState<string>("");
  const [fastStreamCopy, setFastStreamCopy] = useState<boolean>(true);
  const [quality, setQuality] = useState<number>(90);

  const [isDragging, setIsDragging] = useState(false);
  const [phase, setPhase] = useState<LocalPhase>("idle");
  const [stageLabel, setStageLabel] = useState("");
  const [progress, setProgress] = useState<ConversionProgressEvent | null>(null);
  const [result, setResult] = useState<LocalConvertResult | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);

  const activeRef = useRef(active);
  activeRef.current = active;

  const targetOptions = useMemo(() => {
    if (!fileInfo) return [];
    return getTargetFormats(fileInfo.category, fileInfo.extension);
  }, [fileInfo]);

  const loadSelectedPath = useCallback(async (path: string) => {
    setErrorMessage(null);
    setResult(null);
    setProgress(null);
    setPhase("idle");
    try {
      const info = await inspectLocalFile(path);
      setFileInfo(info);
      const nextTargets = getTargetFormats(info.category, info.extension);
      setTargetFormat(nextTargets[0] ?? "");
      if (info.category === "video") {
        setFastStreamCopy(true);
      }
    } catch (err) {
      setFileInfo(null);
      setTargetFormat("");
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  }, []);

  // Listen to native Tauri drag-and-drop events (active only when this tab is visible).
  useEffect(() => {
    if (!isTauriEnvironment()) return;
    let unlisten: (() => void) | undefined;

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (!activeRef.current) return;
        const payload = event.payload;
        if (payload.type === "over" || payload.type === "enter") {
          setIsDragging(true);
        } else if (payload.type === "leave") {
          setIsDragging(false);
        } else if (payload.type === "drop") {
          setIsDragging(false);
          const firstPath = payload.paths[0];
          if (firstPath) {
            void loadSelectedPath(firstPath);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      unlisten?.();
    };
  }, [loadSelectedPath]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void onLocalConversionProgress((event) => {
      setProgress(event);
      if (event.statusLine) {
        setStageLabel(
          event.stage === "converting" ? "Converting file" : stageLabel || "Working"
        );
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, [stageLabel]);

  const handleChooseFile = async () => {
    if (phase === "converting") return;
    if (!isTauriEnvironment()) {
      setErrorMessage(
        "Native file picker requires the Tauri desktop app ('npm run tauri dev')."
      );
      setPhase("error");
      return;
    }

    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: "Choose a media or image file",
        filters: [
          {
            name: "Supported media & images",
            extensions: [...ALL_LOCAL_EXTENSIONS],
          },
          { name: "Video", extensions: [...VIDEO_INPUT_EXTS] },
          { name: "Audio", extensions: [...AUDIO_EXTS] },
          { name: "Images", extensions: [...IMAGE_EXTS] },
        ],
      });
      if (typeof selected === "string" && selected) {
        await loadSelectedPath(selected);
      }
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  };

  const isBusy = phase === "converting";
  const isImage = fileInfo?.category === "image";
  const needsFfmpeg = fileInfo ? fileInfo.category !== "image" : false;
  const showFastStreamCopy =
    fileInfo?.category === "video" &&
    targetFormat !== "" &&
    !isAudioExtension(targetFormat);
  const showQualitySlider =
    isImage && targetFormat !== "" && isLossyImageTarget(targetFormat);

  const handleConvert = async () => {
    if (!fileInfo || !targetFormat || isBusy) return;
    if (needsFfmpeg && !ffmpegReady) {
      setErrorMessage(
        "ffmpeg is required for video and audio conversions. Install ffmpeg and re-check dependencies."
      );
      setPhase("error");
      return;
    }

    setErrorMessage(null);
    setResult(null);
    setProgress(null);
    setCancelling(false);
    setPhase("converting");
    setStageLabel(`Converting to .${targetFormat}`);

    try {
      const res = await convertLocalFile({
        inputPath: fileInfo.path,
        targetFormat,
        fastStreamCopy: showFastStreamCopy ? fastStreamCopy : false,
        quality: showQualitySlider ? quality : undefined,
      });
      setResult(res);
      setPhase("done");
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    } finally {
      setCancelling(false);
    }
  };

  const handleCancel = async () => {
    setCancelling(true);
    try {
      await cancelConversion();
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setCancelling(false);
    }
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await openOutputFolder(path);
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  };

  const handleClearFile = () => {
    setFileInfo(null);
    setTargetFormat("");
    setResult(null);
    setProgress(null);
    setErrorMessage(null);
    setPhase("idle");
  };

  return (
    <div className="converter-shell">
      <header className="view-header">
        <h1 className="view-title">Local converter</h1>
        <p className="view-subtitle">
          Convert video, audio, and still image files directly on your computer.
        </p>
      </header>

      <div
        className={`drop-zone ${isDragging ? "is-dragging" : ""} ${
          isBusy ? "is-disabled" : ""
        }`}
        onDragOver={(e) => {
          e.preventDefault();
          if (!isBusy) setIsDragging(true);
        }}
        onDragLeave={() => setIsDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setIsDragging(false);
        }}
      >
        <div className="drop-zone-copy">
          <p className="drop-zone-title">
            {isDragging
              ? "Drop file to select"
              : "Drag and drop a video, audio, or image file here"}
          </p>
          <p className="drop-zone-sub">
            Supports MP4, MKV, MOV, WebM, AVI, MP3, WAV, FLAC, M4A, OGG, PNG, JPG,
            WebP, GIF, BMP, TIFF, ICO, and AVIF.
          </p>
        </div>
        <button
          type="button"
          className="btn-secondary"
          onClick={() => void handleChooseFile()}
          disabled={isBusy}
        >
          Choose File
        </button>
      </div>

      {fileInfo && (
        <div className="converter-form">
          <div className="file-summary">
            <div className="file-summary-main">
              <span className="file-name">{fileInfo.fileName}</span>
              <span className="file-meta">
                <span className="url-tag is-valid">
                  {categoryLabel(fileInfo.category)}
                </span>
                <code className="mono-id">.{fileInfo.extension}</code>
                <span className="mono-num file-size">
                  {formatFileSize(fileInfo.sizeBytes)}
                </span>
              </span>
            </div>
            <button
              type="button"
              className="btn-link"
              onClick={handleClearFile}
              disabled={isBusy}
            >
              Change file
            </button>
          </div>

          <div className="controls-rule">
            <div className="option-item">
              <label htmlFor="local-target-format" className="field-label">
                Convert to
              </label>
              <select
                id="local-target-format"
                className="compact-select local-select"
                value={targetFormat}
                onChange={(e) => {
                  setTargetFormat(e.target.value);
                  if (phase === "done" || phase === "error") {
                    setPhase("idle");
                    setErrorMessage(null);
                  }
                }}
                disabled={isBusy}
              >
                {targetOptions.map((ext) => (
                  <option key={ext} value={ext}>
                    {ext.toUpperCase()}
                  </option>
                ))}
              </select>
            </div>

            {showFastStreamCopy && (
              <label className="playlist-checkbox-opt">
                <input
                  type="checkbox"
                  checked={fastStreamCopy}
                  onChange={(e) => setFastStreamCopy(e.target.checked)}
                  disabled={isBusy}
                />
                <span>Fast stream copy (no re-encoding when compatible)</span>
              </label>
            )}

            {showQualitySlider && (
              <div className="option-item quality-item">
                <div className="quality-label-row">
                  <label htmlFor="local-quality-slider" className="field-label">
                    Quality
                  </label>
                  <span className="mono-num quality-value">{quality}</span>
                </div>
                <input
                  id="local-quality-slider"
                  type="range"
                  min={1}
                  max={100}
                  value={quality}
                  onChange={(e) => setQuality(Number(e.target.value))}
                  disabled={isBusy}
                  className="quality-slider"
                />
              </div>
            )}
          </div>

          {needsFfmpeg && !ffmpegReady && (
            <p className="field-error">
              ffmpeg is missing from PATH. Install ffmpeg to convert video or audio files.
            </p>
          )}

          <div className="submit-row">
            <div className="dest-preview">
              <span className="dest-label">Saves to</span>
              <code className="dest-path">
                {localOutputDirPreview(baseOutputDir, targetFormat)}
              </code>
            </div>

            <button
              type="button"
              className="btn-primary"
              onClick={() => void handleConvert()}
              disabled={isBusy || !targetFormat || (needsFfmpeg && !ffmpegReady)}
            >
              {isBusy ? "Converting..." : "Convert File"}
            </button>
          </div>
        </div>
      )}

      {isBusy && (
        <ProgressConsole
          mode="single"
          stageLabel={stageLabel}
          singleProgress={progress}
          playlistProgress={null}
          playlistCounts={{ downloaded: 0, skipped: 0, failed: 0 }}
          playlistFeed={[]}
          onCancel={handleCancel}
          cancelling={cancelling}
        />
      )}

      {phase === "done" && result && (
        <section className="stage-section" aria-live="polite">
          <div className="done-row">
            <div>
              <h2 className="done-title">Saved</h2>
              <p className="video-sub">{result.method}</p>
            </div>
            <div className="action-row-inline">
              <button
                type="button"
                className="btn-primary"
                onClick={() => void handleOpenFolder(result.outputDir)}
              >
                Open Folder
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={handleClearFile}
              >
                Convert another
              </button>
            </div>
          </div>

          <div className="path-block">
            <div className="path-row">
              <span className="path-key">File</span>
              <code className="path-value">{result.outputPath}</code>
            </div>
          </div>
        </section>
      )}

      {phase === "error" && errorMessage && (
        <section className="stage-section" role="alert">
          <div className="error-panel">
            <p className="error-title">Could not convert file</p>
            <p className="error-detail">{errorMessage}</p>
          </div>
        </section>
      )}
    </div>
  );
}
