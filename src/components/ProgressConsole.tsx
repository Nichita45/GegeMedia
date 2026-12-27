import type {
  ConversionProgressEvent,
  PlaylistProgressEvent,
} from "../types/converter";

export interface PlaylistLogEntry {
  id: string;
  index: number;
  title: string;
  status: "downloaded" | "skipped" | "failed";
  message: string;
}

interface ProgressConsoleProps {
  mode: "single" | "playlist";
  stageLabel: string;
  singleProgress: ConversionProgressEvent | null;
  playlistProgress: PlaylistProgressEvent | null;
  playlistCounts: { downloaded: number; skipped: number; failed: number };
  playlistFeed: PlaylistLogEntry[];
  onCancel: () => void;
  cancelling: boolean;
}

export function ProgressConsole({
  mode,
  stageLabel,
  singleProgress,
  playlistProgress,
  playlistCounts,
  playlistFeed,
  onCancel,
  cancelling,
}: ProgressConsoleProps) {
  if (mode === "single") {
    const percent = Math.max(0, Math.min(100, singleProgress?.percent ?? 0));
    const indeterminate = singleProgress?.percent == null;

    return (
      <section className="stage-section" aria-live="polite">
        <div className="progress-head">
          <span className="progress-stage">{stageLabel}</span>
          <span className="mono-metric">
            {indeterminate ? "Working" : `${percent.toFixed(1)}%`}
          </span>
        </div>

        <div className="progress-track">
          <div
            className={`progress-fill ${indeterminate ? "is-indeterminate" : ""}`}
            style={indeterminate ? undefined : { width: `${percent}%` }}
          />
        </div>

        <div className="progress-foot">
          <span className="mono-line">
            {singleProgress?.statusLine || "Preparing subprocess..."}
          </span>
          <button
            type="button"
            className="btn-ghost-danger"
            onClick={onCancel}
            disabled={cancelling}
          >
            {cancelling ? "Cancelling..." : "Cancel"}
          </button>
        </div>
      </section>
    );
  }

  const current = playlistProgress?.currentIndex ?? 0;
  const total = playlistProgress?.totalItems ?? 0;
  const processed =
    playlistCounts.downloaded + playlistCounts.skipped + playlistCounts.failed;
  const overallPct = total > 0 ? Math.min(100, (Math.max(current, processed) / total) * 100) : 0;
  const itemPct = Math.max(0, Math.min(100, playlistProgress?.percent ?? 0));

  return (
    <section className="stage-section" aria-live="polite">
      <div className="progress-head">
        <span className="progress-stage">{stageLabel}</span>
        <span className="mono-metric">
          {total > 0 ? `${current} / ${total}` : `${processed} processed`}
        </span>
      </div>

      <div className="progress-track">
        <div
          className={`progress-fill ${total === 0 ? "is-indeterminate" : ""}`}
          style={total === 0 ? undefined : { width: `${overallPct}%` }}
        />
      </div>

      <div className="playlist-current">
        <span className="playlist-current-title">
          {playlistProgress?.title || "Reading playlist entries..."}
        </span>
        <span className="mono-line">
          {playlistProgress?.message || "Waiting for yt-dlp output"}
        </span>
        <div className="progress-track is-thin">
          <div className="progress-fill is-subtle" style={{ width: `${itemPct}%` }} />
        </div>
      </div>

      <div className="playlist-tallies">
        <span className="tally tally-ok">
          Downloaded <span className="mono-num">{playlistCounts.downloaded}</span>
        </span>
        <span className="tally tally-skip">
          Skipped <span className="mono-num">{playlistCounts.skipped}</span>
        </span>
        <span className="tally tally-fail">
          Failed <span className="mono-num">{playlistCounts.failed}</span>
        </span>
        <button
          type="button"
          className="btn-ghost-danger tally-cancel"
          onClick={onCancel}
          disabled={cancelling}
        >
          {cancelling ? "Cancelling..." : "Cancel"}
        </button>
      </div>

      {playlistFeed.length > 0 && (
        <ul className="live-feed" aria-label="Recent playlist items">
          {playlistFeed.map((entry) => (
            <li key={entry.id} className={`feed-item is-${entry.status}`}>
              <span className="feed-index">
                {entry.index > 0 ? String(entry.index).padStart(3, "0") : "---"}
              </span>
              <span className="feed-status">{entry.status}</span>
              <span className="feed-title">{entry.title}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
