import type { OutputFormat } from "../types/converter";

export type YouTubeUrlKind =
  | "empty"
  | "single"
  | "shorts"
  | "playlist"
  | "video_in_playlist"
  | "invalid";

export interface UrlClassification {
  kind: YouTubeUrlKind;
  label: string;
  valid: boolean;
  videoId: string | null;
  playlistId: string | null;
  error?: string;
}

const ALLOWED_HOSTS = new Set([
  "youtube.com",
  "www.youtube.com",
  "m.youtube.com",
  "music.youtube.com",
  "youtu.be",
  "www.youtu.be",
]);

const VALID_ID_RE = /^[A-Za-z0-9_-]{1,128}$/;

export function classifyYouTubeUrl(raw: string): UrlClassification {
  const trimmed = raw.trim();
  if (!trimmed) {
    return {
      kind: "empty",
      label: "",
      valid: false,
      videoId: null,
      playlistId: null,
    };
  }

  if (trimmed.startsWith("-")) {
    return {
      kind: "invalid",
      label: "Invalid URL",
      valid: false,
      videoId: null,
      playlistId: null,
      error: "URL cannot begin with a hyphen.",
    };
  }

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return {
      kind: "invalid",
      label: "Invalid URL",
      valid: false,
      videoId: null,
      playlistId: null,
      error: "Paste a complete https://youtube.com or https://youtu.be link.",
    };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return {
      kind: "invalid",
      label: "Unsupported protocol",
      valid: false,
      videoId: null,
      playlistId: null,
      error: "Only http:// and https:// YouTube URLs are supported.",
    };
  }

  const host = parsed.hostname.toLowerCase();
  if (!ALLOWED_HOSTS.has(host)) {
    return {
      kind: "invalid",
      label: "Unsupported domain",
      valid: false,
      videoId: null,
      playlistId: null,
      error: "Enter a youtube.com or youtu.be URL.",
    };
  }

  const segments = parsed.pathname.split("/").filter(Boolean);
  const rawListId = parsed.searchParams.get("list");
  const playlistId =
    rawListId && VALID_ID_RE.test(rawListId) && !rawListId.startsWith("-")
      ? rawListId
      : null;

  let videoId: string | null = null;
  let isShort = false;

  if (host === "youtu.be" || host === "www.youtu.be") {
    const candidate = segments[0] ?? "";
    if (VALID_ID_RE.test(candidate) && !candidate.startsWith("-")) {
      videoId = candidate;
    }
  } else if (segments[0] === "shorts") {
    const candidate = segments[1] ?? "";
    if (VALID_ID_RE.test(candidate) && !candidate.startsWith("-")) {
      videoId = candidate;
      isShort = true;
    }
  } else if (segments[0] === "watch" || segments.length === 0) {
    const candidate = parsed.searchParams.get("v") ?? "";
    if (VALID_ID_RE.test(candidate) && !candidate.startsWith("-")) {
      videoId = candidate;
    }
  }

  if (videoId && playlistId) {
    return {
      kind: "video_in_playlist",
      label: "Video in playlist",
      valid: true,
      videoId,
      playlistId,
    };
  }

  if (!videoId && playlistId) {
    return {
      kind: "playlist",
      label: "Playlist detected",
      valid: true,
      videoId: null,
      playlistId,
    };
  }

  if (videoId) {
    return {
      kind: isShort ? "shorts" : "single",
      label: isShort ? "YouTube Short" : "Single video",
      valid: true,
      videoId,
      playlistId: null,
    };
  }

  return {
    kind: "invalid",
    label: "Missing ID",
    valid: false,
    videoId: null,
    playlistId: null,
    error:
      "Could not detect a video or playlist ID. Try watch?v=..., youtu.be/..., shorts/..., or playlist?list=...",
  };
}

export function formatDuration(totalSeconds: number | null): string | null {
  if (totalSeconds === null || !Number.isFinite(totalSeconds)) {
    return null;
  }
  const s = Math.max(0, Math.round(totalSeconds));
  const hours = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  const secs = s % 60;
  if (hours > 0) {
    return `${hours}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

export function outputDirPreview(
  baseOutputDir: string,
  format: OutputFormat,
  isPlaylist: boolean,
  playlistId: string | null
): string {
  const cleanBase = baseOutputDir.replace(/[\\/]+$/, "");
  const base = `${cleanBase}\\youtube\\${format}\\`;
  if (!isPlaylist) {
    return base;
  }
  return `${base}<playlist title> - ${playlistId ?? "<id>"}\\`;
}

export function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") {
    return err;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return "An unexpected error occurred.";
}
