import type { OutputFormat } from "../types/converter";

export type InstagramUrlKind = "empty" | "reel" | "post" | "invalid";

export interface InstagramUrlClassification {
  kind: InstagramUrlKind;
  label: string;
  valid: boolean;
  error?: string;
}

const ALLOWED_HOSTS = new Set([
  "instagram.com",
  "www.instagram.com",
  "m.instagram.com",
]);
const SHORTCODE_RE = /^[A-Za-z0-9_-]{4,64}$/;

export function classifyInstagramUrl(raw: string): InstagramUrlClassification {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { kind: "empty", label: "", valid: false };
  }

  if (trimmed.startsWith("-")) {
    return {
      kind: "invalid",
      label: "Invalid URL",
      valid: false,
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
      error: "Paste a full https://www.instagram.com/reel/... link.",
    };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return {
      kind: "invalid",
      label: "Unsupported protocol",
      valid: false,
      error: "Only http:// and https:// Instagram URLs are supported.",
    };
  }

  const host = parsed.hostname.toLowerCase();
  if (!ALLOWED_HOSTS.has(host)) {
    return {
      kind: "invalid",
      label: "Unsupported domain",
      valid: false,
      error: "Enter an instagram.com Reel or post URL.",
    };
  }

  const segments = parsed.pathname.split("/").filter(Boolean);

  if (
    segments.length >= 2 &&
    (segments[0] === "reel" || segments[0] === "reels" || segments[0] === "p") &&
    SHORTCODE_RE.test(segments[1]) &&
    !segments[1].startsWith("-")
  ) {
    return {
      kind: segments[0] === "p" ? "post" : "reel",
      label: segments[0] === "p" ? "Instagram post" : "Instagram Reel",
      valid: true,
    };
  }

  if (
    segments.length >= 3 &&
    (segments[1] === "reel" || segments[1] === "reels" || segments[1] === "p") &&
    SHORTCODE_RE.test(segments[2]) &&
    !segments[2].startsWith("-")
  ) {
    return {
      kind: segments[1] === "p" ? "post" : "reel",
      label: segments[1] === "p" ? "Instagram post" : "Instagram Reel",
      valid: true,
    };
  }

  return {
    kind: "invalid",
    label: "Not a Reel or post",
    valid: false,
    error:
      "Paste a direct Instagram Reel or post link (instagram.com/reel/..., /reels/..., or /p/...).",
  };
}

export function instagramOutputDirPreview(
  baseOutputDir: string,
  format: OutputFormat
): string {
  const cleanBase = baseOutputDir.replace(/[\\/]+$/, "");
  return `${cleanBase}\\instagram\\${format}\\`;
}
