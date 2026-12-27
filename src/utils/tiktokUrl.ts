import type { OutputFormat } from "../types/converter";

export type TikTokUrlKind = "empty" | "video" | "short" | "invalid";

export interface TikTokUrlClassification {
  kind: TikTokUrlKind;
  label: string;
  valid: boolean;
  error?: string;
}

const FULL_HOSTS = new Set(["tiktok.com", "www.tiktok.com", "m.tiktok.com"]);
const SHORT_HOSTS = new Set(["vm.tiktok.com", "vt.tiktok.com"]);
const VALID_TOKEN_RE = /^[A-Za-z0-9_-]{1,64}$/;
const DIGITS_RE = /^[0-9]{1,32}$/;

export function classifyTikTokUrl(raw: string): TikTokUrlClassification {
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
      error: "Paste a full https://www.tiktok.com/... or https://vm.tiktok.com/... link.",
    };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return {
      kind: "invalid",
      label: "Unsupported protocol",
      valid: false,
      error: "Only http:// and https:// TikTok URLs are supported.",
    };
  }

  const host = parsed.hostname.toLowerCase();
  const segments = parsed.pathname.split("/").filter(Boolean);

  if (SHORT_HOSTS.has(host)) {
    const code = segments[0] ?? "";
    if (VALID_TOKEN_RE.test(code) && !code.startsWith("-")) {
      return { kind: "short", label: "Short link", valid: true };
    }
    return {
      kind: "invalid",
      label: "Missing code",
      valid: false,
      error: "Short TikTok link is missing a video code.",
    };
  }

  if (FULL_HOSTS.has(host)) {
    if (
      segments.length >= 3 &&
      segments[0].startsWith("@") &&
      segments[0].length > 1 &&
      segments[1] === "video" &&
      DIGITS_RE.test(segments[2])
    ) {
      return { kind: "video", label: "TikTok video", valid: true };
    }

    if (
      segments.length >= 2 &&
      segments[0] === "t" &&
      VALID_TOKEN_RE.test(segments[1]) &&
      !segments[1].startsWith("-")
    ) {
      return { kind: "short", label: "Short link", valid: true };
    }

    if (segments.length >= 2 && segments[0] === "v") {
      const stem = segments[1].replace(/\.html$/i, "");
      if (DIGITS_RE.test(stem)) {
        return { kind: "video", label: "TikTok video", valid: true };
      }
    }

    return {
      kind: "invalid",
      label: "Not a video link",
      valid: false,
      error:
        "Paste a direct TikTok video link (e.g. tiktok.com/@user/video/..., vm.tiktok.com/..., or vt.tiktok.com/...).",
    };
  }

  return {
    kind: "invalid",
    label: "Unsupported domain",
    valid: false,
    error: "Enter a tiktok.com, vm.tiktok.com, or vt.tiktok.com URL.",
  };
}

export function tiktokOutputDirPreview(
  baseOutputDir: string,
  format: OutputFormat
): string {
  const cleanBase = baseOutputDir.replace(/[\\/]+$/, "");
  return `${cleanBase}\\tiktok\\${format}\\`;
}
