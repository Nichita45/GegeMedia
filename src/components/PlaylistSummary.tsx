import { useState } from "react";
import type { PlaylistItemRecord, PlaylistSummary } from "../types/converter";

type SummaryFilter = "all" | "succeeded" | "skipped" | "failed";

interface PlaylistSummaryProps {
  summary: PlaylistSummary;
  onOpenFolder: (path: string) => void;
  onReset: () => void;
}

interface TaggedRecord extends PlaylistItemRecord {
  status: "succeeded" | "skipped" | "failed";
}

export function PlaylistSummaryView({
  summary,
  onOpenFolder,
  onReset,
}: PlaylistSummaryProps) {
  const [filter, setFilter] = useState<SummaryFilter>(
    summary.failed.length > 0 ? "failed" : "all"
  );
  const [copied, setCopied] = useState(false);

  const allRecords: TaggedRecord[] = [
    ...summary.succeeded.map((item) => ({ ...item, status: "succeeded" as const })),
    ...summary.skipped.map((item) => ({ ...item, status: "skipped" as const })),
    ...summary.failed.map((item) => ({ ...item, status: "failed" as const })),
  ];

  const visible =
    filter === "all"
      ? allRecords
      : allRecords.filter((item) => item.status === filter);

  const handleCopyFailed = async () => {
    const urls = summary.failed
      .map((item) => item.url || item.videoId || "")
      .filter(Boolean)
      .join("\n");
    if (!urls) return;
    try {
      await navigator.clipboard.writeText(urls);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  const stoppedEarly =
    !summary.cancelled &&
    (Boolean(summary.exitError) ||
      (summary.totalItems > 0 && allRecords.length < summary.totalItems));

  const heading = summary.cancelled
    ? "Playlist download cancelled"
    : stoppedEarly
      ? `Playlist stopped early (${allRecords.length} of ${summary.totalItems})`
      : "Playlist complete";

  return (
    <section className="stage-section" aria-label="Playlist summary">
      <div className="summary-header">
        <div>
          <h2 className="video-title">{heading}</h2>
          <p className="video-sub">{summary.playlistTitle}</p>
        </div>
        <div className="action-row-inline">
          <button
            type="button"
            className="btn-primary"
            onClick={() => onOpenFolder(summary.outputDir)}
          >
            Open folder
          </button>
          <button type="button" className="btn-secondary" onClick={onReset}>
            New download
          </button>
        </div>
      </div>

      {summary.exitError && (
        <div className="error-panel" role="alert">
          <p className="error-title">yt-dlp stopped before finishing</p>
          <p className="error-detail">{summary.exitError}</p>
        </div>
      )}

      <div className="path-block">
        <div className="path-row">
          <span className="path-key">Folder</span>
          <code className="path-value">{summary.outputDir}</code>
        </div>
        <div className="path-row">
          <span className="path-key">Archive</span>
          <code className="path-value">{summary.archivePath}</code>
        </div>
      </div>

      <div className="filter-tabs" role="tablist" aria-label="Filter playlist items">
        <button
          type="button"
          role="tab"
          aria-selected={filter === "all"}
          className={`filter-tab ${filter === "all" ? "is-active" : ""}`}
          onClick={() => setFilter("all")}
        >
          All <span className="mono-num">{allRecords.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "succeeded"}
          className={`filter-tab ${filter === "succeeded" ? "is-active" : ""}`}
          onClick={() => setFilter("succeeded")}
        >
          Succeeded <span className="mono-num">{summary.succeeded.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "skipped"}
          className={`filter-tab ${filter === "skipped" ? "is-active" : ""}`}
          onClick={() => setFilter("skipped")}
        >
          Skipped <span className="mono-num">{summary.skipped.length}</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={filter === "failed"}
          className={`filter-tab ${filter === "failed" ? "is-active" : ""}`}
          onClick={() => setFilter("failed")}
        >
          Failed <span className="mono-num">{summary.failed.length}</span>
        </button>

        {summary.failed.length > 0 && (
          <button
            type="button"
            className="btn-link copy-failed-btn"
            onClick={handleCopyFailed}
          >
            {copied ? "Copied" : "Copy failed URLs"}
          </button>
        )}
      </div>

      {visible.length === 0 ? (
        <p className="empty-note">No items in this category.</p>
      ) : (
        <ul className="summary-list">
          {visible.map((item, idx) => (
            <li
              key={`${item.status}-${item.videoId ?? idx}-${item.index ?? idx}`}
              className={`summary-item is-${item.status}`}
            >
              <div className="summary-item-top">
                <span className="feed-status">{item.status}</span>
                <span className="summary-item-title">{item.title}</span>
              </div>
              <div className="summary-item-meta">
                {item.videoId && <code className="mono-id">{item.videoId}</code>}
                {item.url && <span className="mono-url">{item.url}</span>}
                {item.reason && <span className="summary-reason">{item.reason}</span>}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
