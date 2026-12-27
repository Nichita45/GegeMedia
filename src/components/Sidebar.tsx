import type { DependencyStatus } from "../types/converter";

export interface PlatformItem {
  id:
    | "youtube"
    | "tiktok"
    | "facebook"
    | "instagram"
    | "twitter"
    | "local"
    | "cutter"
    | "settings";
  label: string;
}

export const PLATFORMS: readonly PlatformItem[] = [
  { id: "youtube", label: "YouTube" },
  { id: "tiktok", label: "TikTok" },
  { id: "facebook", label: "Facebook" },
  { id: "instagram", label: "Instagram" },
  { id: "twitter", label: "Twitter / X" },
];

export const TOOL_ITEMS: readonly PlatformItem[] = [
  { id: "local", label: "Local Converter" },
  { id: "cutter", label: "Video Cutter" },
];

export const SETTINGS_ITEM: PlatformItem = {
  id: "settings",
  label: "Settings",
};

interface SidebarProps {
  collapsed: boolean;
  onToggleCollapse: () => void;
  activePlatform: PlatformItem["id"];
  onSelectPlatform: (id: PlatformItem["id"]) => void;
  deps: DependencyStatus | null;
  checkingDeps: boolean;
  onRecheckDeps: () => void;
}

function HamburgerIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path d="M2.5 4.5H15.5M2.5 9H15.5M2.5 13.5H15.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
    </svg>
  );
}

function YouTubeGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <rect x="2" y="4" width="16" height="12" rx="3.2" stroke="currentColor" strokeWidth="1.5" />
      <path d="M8.5 7.4L13 10L8.5 12.6V7.4Z" fill="currentColor" />
    </svg>
  );
}

function TikTokGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path
        d="M11.6 3.2V12.5C11.6 14.15 10.25 15.5 8.6 15.5C6.95 15.5 5.6 14.15 5.6 12.5C5.6 10.85 6.95 9.5 8.6 9.5C9 9.5 9.38 9.58 9.72 9.72"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M11.6 3.5C11.95 5.55 13.45 7.05 15.5 7.25"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}

function FacebookGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <rect x="3" y="3" width="14" height="14" rx="3.2" stroke="currentColor" strokeWidth="1.5" />
      <path
        d="M11.4 17V11.1H13.3L13.6 8.8H11.4V7.4C11.4 6.75 11.62 6.3 12.55 6.3H13.7V4.3C13.48 4.27 12.82 4.2 12.05 4.2C10.42 4.2 9.25 5.2 9.25 7.05V8.8H7.3V11.1H9.25V17"
        fill="currentColor"
      />
    </svg>
  );
}

function InstagramGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <rect x="3" y="3" width="14" height="14" rx="4" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="10" cy="10" r="3.2" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="14.1" cy="5.9" r="0.9" fill="currentColor" />
    </svg>
  );
}

function TwitterGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path
        d="M4 3.5L16 16.5M16 3.5L4 16.5"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    </svg>
  );
}

function LocalGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path
        d="M3.5 7.5H15.5M12.5 4.5L15.5 7.5L12.5 10.5M16.5 13H4.5M7.5 10L4.5 13L7.5 16"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function CutterGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <circle cx="5.5" cy="6" r="2.2" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="5.5" cy="14" r="2.2" stroke="currentColor" strokeWidth="1.5" />
      <path
        d="M7.3 7.3L16 14M7.3 12.7L16 6"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SettingsGlyph() {
  return (
    <svg width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <circle cx="10" cy="10" r="2.8" stroke="currentColor" strokeWidth="1.5" />
      <path
        d="M10 3.2V5M10 15V16.8M3.2 10H5M15 10H16.8M5.2 5.2L6.5 6.5M13.5 13.5L14.8 14.8M14.8 5.2L13.5 6.5M6.5 13.5L5.2 14.8"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
      />
    </svg>
  );
}

function PlatformIcon({ id }: { id: PlatformItem["id"] }) {
  switch (id) {
    case "tiktok":
      return <TikTokGlyph />;
    case "facebook":
      return <FacebookGlyph />;
    case "instagram":
      return <InstagramGlyph />;
    case "twitter":
      return <TwitterGlyph />;
    case "local":
      return <LocalGlyph />;
    case "cutter":
      return <CutterGlyph />;
    case "settings":
      return <SettingsGlyph />;
    default:
      return <YouTubeGlyph />;
  }
}

function StatusDot({ ok, checking }: { ok: boolean; checking: boolean }) {
  const cls = checking
    ? "status-dot is-checking"
    : ok
      ? "status-dot is-ok"
      : "status-dot is-missing";
  return <span className={cls} aria-hidden="true" />;
}

export function Sidebar({
  collapsed,
  onToggleCollapse,
  activePlatform,
  onSelectPlatform,
  deps,
  checkingDeps,
  onRecheckDeps,
}: SidebarProps) {
  const renderItem = (item: PlatformItem) => {
    const isActive = item.id === activePlatform;
    return (
      <button
        key={item.id}
        type="button"
        className={`nav-item ${isActive ? "is-active" : ""}`}
        onClick={() => onSelectPlatform(item.id)}
        aria-current={isActive ? "page" : undefined}
        title={collapsed ? item.label : undefined}
      >
        <span className="nav-icon">
          <PlatformIcon id={item.id} />
        </span>
        {!collapsed && <span className="nav-label">{item.label}</span>}
      </button>
    );
  };

  return (
    <aside className={`sidebar ${collapsed ? "is-collapsed" : ""}`} aria-label="Navigation">
      <div className="sidebar-header">
        <button
          type="button"
          className="icon-button"
          onClick={onToggleCollapse}
          aria-expanded={!collapsed}
          aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
          title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        >
          <HamburgerIcon />
        </button>
        {!collapsed && <span className="brand-name">GegeMedia</span>}
      </div>

      <nav className="sidebar-nav">
        {PLATFORMS.map(renderItem)}
        <div className="nav-divider" role="separator" />
        {TOOL_ITEMS.map(renderItem)}
        <div className="nav-divider" role="separator" />
        {renderItem(SETTINGS_ITEM)}
      </nav>

      <div className="sidebar-footer">
        <button
          type="button"
          className="dep-health"
          onClick={onRecheckDeps}
          disabled={checkingDeps}
          title={
            collapsed
              ? `yt-dlp: ${deps?.ytDlp.installed ? "ready" : "missing"}, ffmpeg: ${deps?.ffmpeg.installed ? "ready" : "missing"}`
              : "Re-check yt-dlp and ffmpeg on PATH"
          }
        >
          <div className="dep-health-row">
            <StatusDot ok={Boolean(deps?.ytDlp.installed)} checking={checkingDeps} />
            {!collapsed && <span className="dep-name">yt-dlp</span>}
            {!collapsed && (
              <span className="dep-state">
                {checkingDeps ? "checking" : deps?.ytDlp.installed ? "ready" : "missing"}
              </span>
            )}
          </div>
          <div className="dep-health-row">
            <StatusDot ok={Boolean(deps?.ffmpeg.installed)} checking={checkingDeps} />
            {!collapsed && <span className="dep-name">ffmpeg</span>}
            {!collapsed && (
              <span className="dep-state">
                {checkingDeps ? "checking" : deps?.ffmpeg.installed ? "ready" : "missing"}
              </span>
            )}
          </div>
        </button>
      </div>
    </aside>
  );
}
