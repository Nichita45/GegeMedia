import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  cancelConversion,
  cutVideoToGif,
  cutVideoToMp4,
  inspectCutterVideo,
  isTauriEnvironment,
  onCutterProgress,
  openOutputFolder,
} from "../api/tauri";
import type {
  ConversionProgressEvent,
  CutterVideoInfo,
  LocalConvertResult,
} from "../types/converter";
import { VIDEO_INPUT_EXTS, formatFileSize } from "../utils/localMedia";
import { joinOutputDir } from "../utils/twitterUrl";
import { extractErrorMessage } from "../utils/youtubeUrl";
import { ProgressConsole } from "./ProgressConsole";

type CutterPhase = "idle" | "exporting" | "done" | "error";

interface VideoCutterProps {
  active: boolean;
  ffmpegReady: boolean;
  baseOutputDir: string;
  preloadRequest: { path: string; token: number } | null;
}

function formatTimecode(seconds: number): string {
  const safe = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
  const whole = Math.floor(safe);
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const s = whole % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

function parseTimecode(input: string): number | null {
  const trimmed = input.trim();
  if (!trimmed) return null;

  if (/^\d+(\.\d+)?$/.test(trimmed)) {
    const val = Number(trimmed);
    return Number.isFinite(val) && val >= 0 ? val : null;
  }

  const parts = trimmed.split(":");
  if (parts.length !== 2 && parts.length !== 3) return null;

  const nums = parts.map((p) => Number(p));
  if (nums.some((n) => !Number.isFinite(n) || n < 0)) return null;

  if (nums.length === 2) {
    const [m, s] = nums;
    if (s >= 60) return null;
    return m * 60 + s;
  }
  const [h, m, s] = nums;
  if (m >= 60 || s >= 60) return null;
  return h * 3600 + m * 60 + s;
}

export function VideoCutter({
  active,
  ffmpegReady,
  baseOutputDir,
  preloadRequest,
}: VideoCutterProps) {
  const [videoInfo, setVideoInfo] = useState<CutterVideoInfo | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string>("");
  const [previewFailed, setPreviewFailed] = useState(false);

  const [startSec, setStartSec] = useState(0);
  const [endSec, setEndSec] = useState(0);
  const [startInput, setStartInput] = useState("00:00");
  const [endInput, setEndInput] = useState("00:00");
  const [currentPlayTime, setCurrentPlayTime] = useState(0);

  const [fastCopy, setFastCopy] = useState(true);
  const [gifWidth, setGifWidth] = useState(480);
  const [gifFps, setGifFps] = useState(12);

  const [isDragging, setIsDragging] = useState(false);
  const [phase, setPhase] = useState<CutterPhase>("idle");
  const [stageLabel, setStageLabel] = useState("");
  const [progress, setProgress] = useState<ConversionProgressEvent | null>(null);
  const [result, setResult] = useState<LocalConvertResult | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const activeRef = useRef(active);
  activeRef.current = active;
  const lastPreloadToken = useRef<number | null>(null);

  const loadVideoPath = useCallback(async (path: string) => {
    setErrorMessage(null);
    setResult(null);
    setProgress(null);
    setPreviewFailed(false);
    setPhase("idle");
    try {
      const info = await inspectCutterVideo(path);
      setVideoInfo(info);
      setPreviewUrl(isTauriEnvironment() ? convertFileSrc(info.path) : "");
      const dur = info.durationSeconds > 0 ? info.durationSeconds : 0;
      setStartSec(0);
      setEndSec(dur);
      setStartInput(formatTimecode(0));
      setEndInput(formatTimecode(dur));
      setCurrentPlayTime(0);
    } catch (err) {
      setVideoInfo(null);
      setPreviewUrl("");
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  }, []);

  // Auto-load a video when triggered from YouTube's "Cut newest downloaded video?" button.
  useEffect(() => {
    if (!preloadRequest || preloadRequest.token === lastPreloadToken.current) {
      return;
    }
    lastPreloadToken.current = preloadRequest.token;
    void loadVideoPath(preloadRequest.path);
  }, [preloadRequest, loadVideoPath]);

  // Native drag-and-drop (active only when this tab is shown).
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
            void loadVideoPath(firstPath);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      unlisten?.();
    };
  }, [loadVideoPath]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    void onCutterProgress((event) => {
      setProgress(event);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      unlisten?.();
    };
  }, []);

  const handleChooseVideo = async () => {
    if (phase === "exporting") return;
    if (!isTauriEnvironment()) {
      setErrorMessage("Native file picker requires the GegeMedia desktop app.");
      setPhase("error");
      return;
    }

    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: "Choose a video to cut",
        filters: [{ name: "Video files", extensions: [...VIDEO_INPUT_EXTS] }],
      });
      if (typeof selected === "string" && selected) {
        await loadVideoPath(selected);
      }
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  };

  const duration = videoInfo?.durationSeconds ?? 0;

  const rangeValidationError = useMemo(() => {
    if (!videoInfo) return null;
    if (startSec < 0) return "Start time cannot be negative.";
    if (endSec <= startSec) return "End time must be after start time.";
    if (duration > 0 && endSec > duration + 0.5) {
      return `End time cannot exceed video length (${formatTimecode(duration)}).`;
    }
    return null;
  }, [videoInfo, startSec, endSec, duration]);

  const applyStart = (sec: number) => {
    const clamped = Math.max(0, duration > 0 ? Math.min(sec, duration) : sec);
    setStartSec(clamped);
    setStartInput(formatTimecode(clamped));
  };

  const applyEnd = (sec: number) => {
    const clamped = Math.max(0, duration > 0 ? Math.min(sec, duration) : sec);
    setEndSec(clamped);
    setEndInput(formatTimecode(clamped));
  };

  const handleStartInputChange = (raw: string) => {
    setStartInput(raw);
    const parsed = parseTimecode(raw);
    if (parsed !== null) {
      setStartSec(parsed);
    }
  };

  const handleEndInputChange = (raw: string) => {
    setEndInput(raw);
    const parsed = parseTimecode(raw);
    if (parsed !== null) {
      setEndSec(parsed);
    }
  };

  const handleSetStartToCurrent = () => {
    const t = videoRef.current?.currentTime ?? currentPlayTime;
    applyStart(t);
  };

  const handleSetEndToCurrent = () => {
    const t = videoRef.current?.currentTime ?? currentPlayTime;
    applyEnd(t);
  };

  const handleExport = async (mode: "mp4" | "gif") => {
    if (!videoInfo || rangeValidationError || phase === "exporting") return;
    if (!ffmpegReady) {
      setErrorMessage("ffmpeg is required for cutting and GIF export. Install ffmpeg and re-check dependencies.");
      setPhase("error");
      return;
    }

    setErrorMessage(null);
    setResult(null);
    setProgress(null);
    setCancelling(false);
    setPhase("exporting");
    setStageLabel(mode === "mp4" ? "Exporting trimmed MP4" : "Generating animated GIF");

    try {
      const res =
        mode === "mp4"
          ? await cutVideoToMp4({
              inputPath: videoInfo.path,
              startSeconds: startSec,
              endSeconds: endSec,
              fastCopy,
            })
          : await cutVideoToGif({
              inputPath: videoInfo.path,
              startSeconds: startSec,
              endSeconds: endSec,
              width: gifWidth,
              fps: gifFps,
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

  const isBusy = phase === "exporting";
  const clipLength = Math.max(0, endSec - startSec);
  const startPct = duration > 0 ? Math.min(100, Math.max(0, (startSec / duration) * 100)) : 0;
  const endPct = duration > 0 ? Math.min(100, Math.max(startPct, (endSec / duration) * 100)) : 100;

  return (
    <div className="converter-shell">
      <header className="view-header">
        <h1 className="view-title">Video cutter</h1>
        <p className="view-subtitle">
          Trim local videos to MP4 or turn any selected clip into an animated GIF.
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
              ? "Drop video to load"
              : "Drag and drop a video file here"}
          </p>
          <p className="drop-zone-sub">
            Supports MP4, MKV, MOV, WebM, and AVI.
          </p>
        </div>
        <button
          type="button"
          className="btn-secondary"
          onClick={() => void handleChooseVideo()}
          disabled={isBusy}
        >
          Choose Video
        </button>
      </div>

      {videoInfo && (
        <div className="converter-form">
          <div className="file-summary">
            <div className="file-summary-main">
              <span className="file-name">{videoInfo.fileName}</span>
              <span className="file-meta">
                <code className="mono-id">.{videoInfo.extension}</code>
                {videoInfo.width && videoInfo.height && (
                  <span className="mono-num file-size">
                    {videoInfo.width}×{videoInfo.height}
                  </span>
                )}
                <span className="mono-num file-size">
                  {formatTimecode(videoInfo.durationSeconds)}
                </span>
                <span className="mono-num file-size">
                  {formatFileSize(videoInfo.sizeBytes)}
                </span>
              </span>
            </div>
            <button
              type="button"
              className="btn-link"
              onClick={() => {
                setVideoInfo(null);
                setPreviewUrl("");
                setResult(null);
                setPhase("idle");
              }}
              disabled={isBusy}
            >
              Clear
            </button>
          </div>

          {previewUrl && !previewFailed ? (
            <div className="cutter-player-wrap">
              <video
                ref={videoRef}
                src={previewUrl}
                controls
                className="cutter-video"
                onTimeUpdate={(e) =>
                  setCurrentPlayTime(e.currentTarget.currentTime)
                }
                onError={() => setPreviewFailed(true)}
              />
            </div>
          ) : (
            <div className="cutter-preview-fallback">
              Inline preview is unavailable for this codec in WebView2, but trimming and GIF export still work using exact timestamps.
            </div>
          )}

          {duration > 0 && (
            <div className="trim-timeline">
              <div className="timeline-track">
                <div
                  className="timeline-selection"
                  style={{ left: `${startPct}%`, width: `${endPct - startPct}%` }}
                />
                <input
                  type="range"
                  min={0}
                  max={duration}
                  step={0.1}
                  value={Math.min(startSec, duration)}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    applyStart(Math.min(v, Math.max(0, endSec - 0.1)));
                  }}
                  disabled={isBusy}
                  className="dual-range"
                  aria-label="Clip start time"
                />
                <input
                  type="range"
                  min={0}
                  max={duration}
                  step={0.1}
                  value={Math.min(endSec, duration)}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    applyEnd(Math.max(v, startSec + 0.1));
                  }}
                  disabled={isBusy}
                  className="dual-range"
                  aria-label="Clip end time"
                />
              </div>
              <div className="timeline-meta">
                <span className="mono-num">
                  Playhead {formatTimecode(currentPlayTime)}
                </span>
                <span className="mono-num">
                  Clip length {formatTimecode(clipLength)}
                </span>
              </div>
            </div>
          )}

          <div className="trim-controls-grid">
            <div className="time-box">
              <label htmlFor="cutter-start" className="field-label">
                Start time (MM:SS or HH:MM:SS)
              </label>
              <div className="time-input-row">
                <input
                  id="cutter-start"
                  type="text"
                  className="time-input"
                  value={startInput}
                  onChange={(e) => handleStartInputChange(e.target.value)}
                  onBlur={() => setStartInput(formatTimecode(startSec))}
                  disabled={isBusy}
                />
                <button
                  type="button"
                  className="btn-secondary btn-compact"
                  onClick={handleSetStartToCurrent}
                  disabled={isBusy || previewFailed}
                >
                  Set Start to Current
                </button>
              </div>
            </div>

            <div className="time-box">
              <label htmlFor="cutter-end" className="field-label">
                End time (MM:SS or HH:MM:SS)
              </label>
              <div className="time-input-row">
                <input
                  id="cutter-end"
                  type="text"
                  className="time-input"
                  value={endInput}
                  onChange={(e) => handleEndInputChange(e.target.value)}
                  onBlur={() => setEndInput(formatTimecode(endSec))}
                  disabled={isBusy}
                />
                <button
                  type="button"
                  className="btn-secondary btn-compact"
                  onClick={handleSetEndToCurrent}
                  disabled={isBusy || previewFailed}
                >
                  Set End to Current
                </button>
              </div>
            </div>
          </div>

          {rangeValidationError && (
            <p className="field-error">{rangeValidationError}</p>
          )}

          <div className="controls-rule">
            <label className="playlist-checkbox-opt">
              <input
                type="checkbox"
                checked={fastCopy}
                onChange={(e) => setFastCopy(e.target.checked)}
                disabled={isBusy}
              />
              <span>Fast copy (no re-encoding)</span>
            </label>

            <div className="playlist-options">
              <div className="option-item">
                <label htmlFor="gif-width" className="field-label">
                  GIF width
                </label>
                <select
                  id="gif-width"
                  className="compact-select"
                  value={gifWidth}
                  onChange={(e) => setGifWidth(Number(e.target.value))}
                  disabled={isBusy}
                >
                  <option value={320}>320 px</option>
                  <option value={480}>480 px</option>
                  <option value={640}>640 px</option>
                  <option value={720}>720 px</option>
                </select>
              </div>

              <div className="option-item">
                <label htmlFor="gif-fps" className="field-label">
                  GIF FPS
                </label>
                <select
                  id="gif-fps"
                  className="compact-select"
                  value={gifFps}
                  onChange={(e) => setGifFps(Number(e.target.value))}
                  disabled={isBusy}
                >
                  <option value={10}>10 fps</option>
                  <option value={12}>12 fps</option>
                  <option value={15}>15 fps</option>
                  <option value={20}>20 fps</option>
                </select>
              </div>
            </div>
          </div>

          {!ffmpegReady && (
            <p className="field-error">
              ffmpeg is missing from PATH. Install ffmpeg to trim videos or export GIFs.
            </p>
          )}

          <div className="submit-row">
            <div className="dest-preview">
              <span className="dest-label">Saves to</span>
              <code className="dest-path">
                {joinOutputDir(baseOutputDir, "cutter", "mp4 | gif")}
              </code>
            </div>

            <div className="action-row-inline">
              <button
                type="button"
                className="btn-primary"
                onClick={() => void handleExport("mp4")}
                disabled={isBusy || !ffmpegReady || Boolean(rangeValidationError)}
              >
                Export as MP4
              </button>
              <button
                type="button"
                className="btn-secondary"
                onClick={() => void handleExport("gif")}
                disabled={isBusy || !ffmpegReady || Boolean(rangeValidationError)}
              >
                Export as GIF
              </button>
            </div>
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
            <p className="error-title">Could not export clip</p>
            <p className="error-detail">{errorMessage}</p>
          </div>
        </section>
      )}
    </div>
  );
}
