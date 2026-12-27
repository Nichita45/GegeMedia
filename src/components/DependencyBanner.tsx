import type { DependencyStatus } from "../types/converter";

interface DependencyBannerProps {
  deps: DependencyStatus | null;
  runtimeError: string | null;
  checking: boolean;
  onRecheck: () => void;
}

export function DependencyBanner({
  deps,
  runtimeError,
  checking,
  onRecheck,
}: DependencyBannerProps) {
  if (runtimeError) {
    return (
      <div className="banner banner-error" role="alert">
        <div className="banner-body">
          <p className="banner-title">Desktop backend unavailable</p>
          <p className="banner-detail">{runtimeError}</p>
        </div>
        <button
          type="button"
          className="btn-secondary"
          onClick={onRecheck}
          disabled={checking}
        >
          {checking ? "Checking..." : "Re-check"}
        </button>
      </div>
    );
  }

  if (!deps || deps.allReady) {
    return null;
  }

  const missing: { name: string; cmd: string; detail: string | null }[] = [];
  if (!deps.ytDlp.installed) {
    missing.push({
      name: "yt-dlp",
      cmd: "winget install yt-dlp.yt-dlp",
      detail: deps.ytDlp.error,
    });
  }
  if (!deps.ffmpeg.installed) {
    missing.push({
      name: "ffmpeg",
      cmd: "winget install Gyan.FFmpeg",
      detail: deps.ffmpeg.error,
    });
  }

  return (
    <div className="banner banner-error" role="alert">
      <div className="banner-body">
        <p className="banner-title">
          Missing required {missing.length === 1 ? "tool" : "tools"}:{" "}
          {missing.map((m) => m.name).join(" and ")}
        </p>
        <p className="banner-detail">
          Install on Windows and add to PATH, then re-check:
        </p>
        <div className="banner-commands">
          {missing.map((m) => (
            <code key={m.name} className="inline-code">
              {m.cmd}
            </code>
          ))}
        </div>
      </div>
      <button
        type="button"
        className="btn-secondary"
        onClick={onRecheck}
        disabled={checking}
      >
        {checking ? "Checking..." : "Re-check"}
      </button>
    </div>
  );
}
