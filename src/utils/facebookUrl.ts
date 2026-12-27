import type { OutputFormat } from "../types/converter";

export type FacebookUrlKind = "empty" | "video" | "reel" | "short" | "invalid";

export interface FacebookUrlClassification {
  kind: FacebookUrlKind;
  label: string;
  valid: boolean;
  error?: string;
}

const FULL_HOSTS = new Set([
  "facebook.com",
  "www.facebook.com",
  "m.facebook.com",
  "web.facebook.com",
]);
const SHORT_HOSTS = new Set(["fb.watch", "www.fb.watch"]);
const TOKEN_RE = /^[A-Za-z0-9_-]{1,64}$/;
const DIGITS_RE = /^[0-9]{1,32}$/;

export function classifyFacebookUrl(raw: string): FacebookUrlClassification {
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
      error: "Paste a full https://www.facebook.com/... or https://fb.watch/... link.",
    };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return {
      kind: "invalid",
      label: "Unsupported protocol",
      valid: false,
      error: "Only http:// and https:// Facebook URLs are supported.",
    };
  }

  const host = parsed.hostname.toLowerCase();
  const segments = parsed.pathname.split("/").filter(Boolean);

  if (SHORT_HOSTS.has(host)) {
    const token = segments[0] ?? "";
    if (TOKEN_RE.test(token) && !token.startsWith("-")) {
      return { kind: "short", label: "Short link", valid: true };
    }
    return {
      kind: "invalid",
      label: "Missing ID",
      valid: false,
      error: "Short fb.watch link is missing a video ID.",
    };
  }

  if (FULL_HOSTS.has(host)) {
    if (segments[0] === "watch") {
      const v = parsed.searchParams.get("v") ?? "";
      if (DIGITS_RE.test(v)) {
        return { kind: "video", label: "Facebook video", valid: true };
      }
      return {
        kind: "invalid",
        label: "Missing video ID",
        valid: false,
        error: "Facebook watch link is missing a valid v= video ID.",
      };
    }

    if (
      segments.length >= 2 &&
      segments[0] === "reel" &&
      TOKEN_RE.test(segments[1]) &&
      !segments[1].startsWith("-")
    ) {
      return { kind: "reel", label: "Facebook Reel", valid: true };
    }

    const videosIdx = segments.indexOf("videos");
    if (videosIdx >= 0) {
      const tail = segments.slice(videosIdx + 1);
      if (tail.some((s) => DIGITS_RE.test(s))) {
        return { kind: "video", label: "Facebook video", valid: true };
      }
    }

    if (
      segments.length >= 3 &&
      segments[0] === "share" &&
      (segments[1] === "r" || segments[1] === "v") &&
      TOKEN_RE.test(segments[2]) &&
      !segments[2].startsWith("-")
    ) {
      return { kind: "short", label: "Share link", valid: true };
    }

    return {
      kind: "invalid",
      label: "Not a video link",
      valid: false,
      error:
        "Paste a direct Facebook video or Reel link (watch/?v=..., .../videos/..., /reel/..., or fb.watch/...).",
    };
  }

  return {
    kind: "invalid",
    label: "Unsupported domain",
    valid: false,
    error: "Enter a facebook.com or fb.watch URL.",
  };
}

export function facebookOutputDirPreview(
  baseOutputDir: string,
  format: OutputFormat
): string {
  const cleanBase = baseOutputDir.replace(/[\\/]+$/, "");
  return `${cleanBase}\\facebook\\${format}\\`;
}
