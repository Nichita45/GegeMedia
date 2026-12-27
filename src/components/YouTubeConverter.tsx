import { useEffect, useMemo, useRef, useState } from "react";
import {
  cancelConversion,
  convertPlaylist,
  convertToMp3,
  convertToMp4,
  getVideoInfo,
  onConversionProgress,
  onPlaylistProgress,
  openOutputFolder,
} from "../api/tauri";
import {
  RESOLUTION_HEIGHTS,
  type ConversionProgressEvent,
  type ConvertResult,
  type OutputFormat,
  type PlaylistProgressEvent,
  type PlaylistSummary,
  type VideoInfo,
} from "../types/converter";
import {
  classifyYouTubeUrl,
  extractErrorMessage,
  outputDirPreview,
} from "../utils/youtubeUrl";
import { PlaylistSummaryView } from "./PlaylistSummary";
import { ProgressConsole, type PlaylistLogEntry } from "./ProgressConsole";
import { ResolutionPicker } from "./ResolutionPicker";

type WorkflowPhase =
  | "idle"
  | "fetching_metadata"
  | "picking_resolution"
  | "converting_single"
  | "converting_playlist"
  | "done_single"
  | "done_playlist"
  | "error";

const MAX_LIVE_FEED_ITEMS = 200;

interface YouTubeConverterProps {
  dependenciesReady: boolean;
  baseOutputDir: string;
  onCutVideo: (filePath: string) => void;
}

export function YouTubeConverter({
  dependenciesReady,
  baseOutputDir,
  onCutVideo,
}: YouTubeConverterProps) {
  const [url, setUrl] = useState("");
  const [format, setFormat] = useState<OutputFormat>("mp3");
  const [downloadEntirePlaylist, setDownloadEntirePlaylist] = useState(false);
  const [playlistMaxHeight, setPlaylistMaxHeight] = useState<number>(1080);
  const [minSleepSeconds, setMinSleepSeconds] = useState<number>(2);
  const [maxSleepSeconds, setMaxSleepSeconds] = useState<number>(5);
  const [restrictFilenames, setRestrictFilenames] = useState<boolean>(false);

  const [phase, setPhase] = useState<WorkflowPhase>("idle");
  const [stageLabel, setStageLabel] = useState("");
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [videoInfo, setVideoInfo] = useState<VideoInfo | null>(null);
  const [selectedHeight, setSelectedHeight] = useState<number>(720);
  const [singleResult, setSingleResult] = useState<ConvertResult | null>(null);
  const [playlistSummary, setPlaylistSummary] = useState<PlaylistSummary | null>(
    null
  );

  const [singleProgress, setSingleProgress] =
    useState<ConversionProgressEvent | null>(null);
  const [playlistProgress, setPlaylistProgress] =
    useState<PlaylistProgressEvent | null>(null);
  const [playlistCounts, setPlaylistCounts] = useState({
    downloaded: 0,
    skipped: 0,
    failed: 0,
  });
  const [playlistFeed, setPlaylistFeed] = useState<PlaylistLogEntry[]>([]);
  const [cancelling, setCancelling] = useState(false);

  const seenPlaylistItems = useRef<Set<string>>(new Set());

  const classification = useMemo(() => classifyYouTubeUrl(url), [url]);

  const effectivePlaylistMode =
    classification.kind === "playlist" ||
    (classification.kind === "video_in_playlist" && downloadEntirePlaylist);

  // Reset the playlist toggle whenever the pasted URL changes away from a watch+list link.
  useEffect(() => {
    if (classification.kind === "single" || classification.kind === "shorts") {
      setDownloadEntirePlaylist(false);
    }
  }, [classification.kind]);

  // Subscribe to Tauri progress events once.
  useEffect(() => {
    let unlistenSingle: (() => void) | undefined;
    let unlistenPlaylist: (() => void) | undefined;

    void onConversionProgress((event) => {
      setSingleProgress(event);
      if (event.stage === "converting") {
        setStageLabel("Encoding MP3");
      } else if (event.stage === "merging") {
        setStageLabel("Merging MP4");
      } else if (event.stage === "downloading") {
        setStageLabel("Downloading stream");
      }
    }).then((fn) => {
      unlistenSingle = fn;
    });

    void onPlaylistProgress((event) => {
      setPlaylistProgress(event);
      if (event.totalItems > 0 && event.currentIndex > 0) {
        setStageLabel("Converting playlist");
      }

      if (
        event.status === "downloaded" ||
        event.status === "skipped" ||
        event.status === "failed"
      ) {
        const terminalStatus = event.status;
        const key = `${terminalStatus}:${event.videoId ?? event.currentIndex}:${event.title}`;
        if (!seenPlaylistItems.current.has(key)) {
          seenPlaylistItems.current.add(key);
          setPlaylistCounts((prev) => ({
            ...prev,
            [terminalStatus]: prev[terminalStatus] + 1,
          }));
          setPlaylistFeed((prev) => {
            const next: PlaylistLogEntry[] = [
              {
                id: `${key}-${Date.now()}`,
                index: event.currentIndex,
                title: event.title,
                status: terminalStatus,
                message: event.message,
              },
              ...prev,
            ];
            return next.slice(0, MAX_LIVE_FEED_ITEMS);
          });
        }
      }
    }).then((fn) => {
      unlistenPlaylist = fn;
    });

    return () => {
      unlistenSingle?.();
      unlistenPlaylist?.();
    };
  }, []);

  const isBusy =
    phase === "fetching_metadata" ||
    phase === "converting_single" ||
    phase === "converting_playlist";

  const clearFeedback = () => {
    setErrorMessage(null);
    setSingleResult(null);
    setPlaylistSummary(null);
    setSingleProgress(null);
    setPlaylistProgress(null);
    setPlaylistCounts({ downloaded: 0, skipped: 0, failed: 0 });
    setPlaylistFeed([]);
    seenPlaylistItems.current.clear();
    setCancelling(false);
  };

  const handlePrimaryAction = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (isBusy || !dependenciesReady) return;

    if (!classification.valid) {
      setPhase("error");
      setErrorMessage(
        classification.error || "Enter a valid YouTube video, Short, or playlist URL."
      );
      return;
    }

    clearFeedback();

    // Playlist conversion bypasses the per-video picker and uses the resolution cap.
    if (effectivePlaylistMode) {
      const safeMin = Math.max(0, Math.min(120, Number(minSleepSeconds) || 0));
      const safeMax = Math.max(safeMin, Math.min(180, Number(maxSleepSeconds) || safeMin));

      setPhase("converting_playlist");
      setStageLabel("Reading playlist");
      try {
        const summary = await convertPlaylist({
          url: url.trim(),
          format,
          maxHeight: format === "mp4" ? playlistMaxHeight : undefined,
          minSleepSeconds: safeMin,
          maxSleepSeconds: safeMax,
          restrictFilenames,
        });
        setPlaylistSummary(summary);
        setPhase("done_playlist");
      } catch (err) {
        setErrorMessage(extractErrorMessage(err));
        setPhase("error");
      } finally {
        setCancelling(false);
      }
      return;
    }

    // Single video MP3 starts immediately at 192 kbps.
    if (format === "mp3") {
      setPhase("converting_single");
      setStageLabel("Starting MP3 download");
      try {
        const result = await convertToMp3(url.trim());
        setSingleResult(result);
        setPhase("done_single");
      } catch (err) {
        setErrorMessage(extractErrorMessage(err));
        setPhase("error");
      } finally {
        setCancelling(false);
      }
      return;
    }

    // Single video MP4 first inspects available resolutions (144p–1080p).
    setPhase("fetching_metadata");
    setStageLabel("Fetching available resolutions");
    try {
      const info = await getVideoInfo(url.trim());
      setVideoInfo(info);
      setSelectedHeight(info.defaultHeight);
      setPhase("picking_resolution");
    } catch (err) {
      setErrorMessage(extractErrorMessage(err));
      setPhase("error");
    }
  };

  const handleConfirmMp4 = async () => {
    if (!videoInfo || isBusy) return;
    clearFeedback();
    setPhase("converting_single");
    setStageLabel(`Downloading MP4 (${selectedHeight}p max)`);

    try {
      const result = await convertToMp4(
        url.trim(),
        selectedHeight,
        videoInfo.isVertical
      );
      setSingleResult(result);
      setPhase("done_single");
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

  const handleReset = () => {
    clearFeedback();
    setVideoInfo(null);
    setPhase("idle");
  };

  const destPreview = outputDirPreview(
    baseOutputDir,
    format,
    effectivePlaylistMode,
    classification.playlistId
  );

  const primaryButtonLabel = effectivePlaylistMode
    ? "Convert playlist"
    : format === "mp4" && phase !== "picking_resolution"
      ? "Convert Video"
      : "Convert Video";

  return (
    <div className="converter-shell">
      <header className="view-header">
        <h1 className="view-title">YouTube converter</h1>
        <p className="view-subtitle">
          Save single videos, Shorts, or full playlists directly to disk.
        </p>
      </header>

      <form className="converter-form" onSubmit={handlePrimaryAction} noValidate>
        <div className="field-block">
          <div className="field-label-row">
            <label htmlFor="yt-url-input" className="field-label">
              Video or playlist URL
            </label>
            {classification.kind !== "empty" && (
              <span
                className={`url-tag ${
                  classification.valid ? "is-valid" : "is-invalid"
                }`}
              >
                {classification.label}
              </span>
            )}
          </div>
          <input
            id="yt-url-input"
            type="url"
            className={`url-input ${
              classification.kind === "invalid" ? "has-error" : ""
            }`}
            placeholder="https://www.youtube.com/watch?v=... or /playlist?list=..."
            value={url}
            onChange={(e) => {
              setUrl(e.target.value);
              if (phase === "picking_resolution" || phase === "error" || phase === "done_single" || phase === "done_playlist") {
                setPhase("idle");
                setErrorMessage(null);
              }
            }}
            disabled={isBusy}
            autoComplete="off"
            spellCheck={false}
          />
          {classification.kind === "invalid" && classification.error && (
            <p className="field-error">{classification.error}</p>
          )}
        </div>

        {classification.kind === "video_in_playlist" && (
          <label className="playlist-toggle">
            <input
              type="checkbox"
              checked={downloadEntirePlaylist}
              onChange={(e) => setDownloadEntirePlaylist(e.target.checked)}
              disabled={isBusy}
            />
            <span>Download entire playlist</span>
            <span className="toggle-hint">
              Leave unchecked to convert only this video.
            </span>
          </label>
        )}

        <div className="controls-rule">
          <fieldset className="format-fieldset" disabled={isBusy}>
            <legend className="field-label">Format</legend>
            <div className="format-radios">
              <label className={`format-option ${format === "mp3" ? "is-selected" : ""}`}>
                <input
                  type="radio"
                  name="output-format"
                  value="mp3"
                  checked={format === "mp3"}
                  onChange={() => {
                    setFormat("mp3");
                    if (phase === "picking_resolution") setPhase("idle");
                  }}
                />
                <span className="format-name">MP3</span>
                <span className="format-spec">192 kbps audio</span>
              </label>

              <label className={`format-option ${format === "mp4" ? "is-selected" : ""}`}>
                <input
                  type="radio"
                  name="output-format"
                  value="mp4"
                  checked={format === "mp4"}
                  onChange={() => setFormat("mp4")}
                />
                <span className="format-name">MP4</span>
                <span className="format-spec">144p to 1080p video</span>
              </label>
            </div>
          </fieldset>

          {effectivePlaylistMode && (
            <div className="playlist-options">
              {format === "mp4" && (
                <div className="option-item">
                  <label htmlFor="pl-max-res" className="field-label">
                    Max resolution
                  </label>
                  <select
                    id="pl-max-res"
                    className="compact-select"
                    value={playlistMaxHeight}
                    onChange={(e) => setPlaylistMaxHeight(Number(e.target.value))}
                    disabled={isBusy}
                  >
                    {RESOLUTION_HEIGHTS.map((h) => (
                      <option key={h} value={h}>
                        {h}p
                      </option>
                    ))}
                  </select>
                </div>
              )}

              <div className="option-item">
                <label htmlFor="sleep-min" className="field-label">
                  Sleep delay (seconds)
                </label>
                <div className="sleep-inputs">
                  <input
                    id="sleep-min"
                    type="number"
                    min={0}
                    max={120}
                    className="compact-number"
                    value={minSleepSeconds}
                    onChange={(e) => setMinSleepSeconds(Number(e.target.value))}
                    disabled={isBusy}
                    aria-label="Minimum sleep interval in seconds"
                  />
                  <span className="sleep-sep">to</span>
                  <input
                    id="sleep-max"
                    type="number"
                    min={minSleepSeconds}
                    max={180}
                    className="compact-number"
                    value={maxSleepSeconds}
                    onChange={(e) => setMaxSleepSeconds(Number(e.target.value))}
                    disabled={isBusy}
                    aria-label="Maximum sleep interval in seconds"
                  />
                </div>
              </div>

              <label className="playlist-checkbox-opt">
                <input
                  type="checkbox"
                  checked={restrictFilenames}
                  onChange={(e) => setRestrictFilenames(e.target.checked)}
                  disabled={isBusy}
                />
                <span>ASCII-only filenames</span>
              </label>
            </div>
          )}
        </div>

        <div className="submit-row">
          <div className="dest-preview">
            <span className="dest-label">Saves to</span>
            <code className="dest-path">{destPreview}</code>
          </div>

          {phase !== "picking_resolution" && (
            <button
              type="submit"
              className="btn-primary"
              disabled={isBusy || !dependenciesReady || !classification.valid}
            >
              {phase === "fetching_metadata"
                ? "Checking formats..."
                : primaryButtonLabel}
            </button>
          )}
        </div>
      </form>

      {phase === "fetching_metadata" && (
        <section className="stage-section" aria-live="polite">
          <div className="progress-head">
            <span className="progress-stage">{stageLabel}</span>
            <span className="mono-metric">Working</span>
          </div>
          <div className="progress-track">
            <div className="progress-fill is-indeterminate" />
          </div>
        </section>
      )}

      {phase === "picking_resolution" && videoInfo && (
        <ResolutionPicker
          videoInfo={videoInfo}
          selectedHeight={selectedHeight}
          onSelectHeight={setSelectedHeight}
          onConfirm={handleConfirmMp4}
          onBack={handleReset}
          disabled={isBusy}
        />
      )}

      {(phase === "converting_single" || phase === "converting_playlist") && (
        <ProgressConsole
          mode={phase === "converting_playlist" ? "playlist" : "single"}
          stageLabel={stageLabel}
          singleProgress={singleProgress}
          playlistProgress={playlistProgress}
          playlistCounts={playlistCounts}
          playlistFeed={playlistFeed}
          onCancel={handleCancel}
          cancelling={cancelling}
        />
      )}

      {phase === "done_single" && singleResult && (
        <section className="stage-section" aria-live="polite">
          <div className="done-row">
            <div>
              <h2 className="done-title">
                {singleResult.alreadyExisted
                  ? "Already downloaded"
                  : "Saved"}
              </h2>
              {singleResult.title && (
                <p className="video-sub">{singleResult.title}</p>
              )}
            </div>
            <div className="action-row-inline">
              <button
                type="button"
                className="btn-primary"
                onClick={() => handleOpenFolder(singleResult.outputDir)}
              >
                Open folder
              </button>
              {singleResult.outputPath.toLowerCase().endsWith(".mp4") && (
                <button
                  type="button"
                  className="btn-secondary"
                  onClick={() => onCutVideo(singleResult.outputPath)}
                >
                  Cut newest downloaded video?
                </button>
              )}
              <button
                type="button"
                className="btn-secondary"
                onClick={handleReset}
              >
                New download
              </button>
            </div>
          </div>

          <div className="path-block">
            <div className="path-row">
              <span className="path-key">File</span>
              <code className="path-value">{singleResult.outputPath}</code>
            </div>
          </div>
        </section>
      )}

      {phase === "done_playlist" && playlistSummary && (
        <PlaylistSummaryView
          summary={playlistSummary}
          onOpenFolder={handleOpenFolder}
          onReset={handleReset}
        />
      )}

      {phase === "error" && errorMessage && (
        <section className="stage-section" role="alert">
          <div className="error-panel">
            <p className="error-title">Could not complete request</p>
            <p className="error-detail">{errorMessage}</p>
          </div>
        </section>
      )}
    </div>
  );
}
