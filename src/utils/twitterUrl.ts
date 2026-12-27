import type { TwitterFormat } from "../types/converter";

export type TwitterUrlKind = "empty" | "status" | "invalid";

export interface TwitterUrlClassification {
  kind: TwitterUrlKind;
  label: string;
  valid: boolean;
  error?: string;
}

const ALLOWED_HOSTS = new Set([
  "twitter.com",
  "www.twitter.com",
  "mobile.twitter.com",
  "x.com",
  "www.x.com",
  "mobile.x.com",
  "fxtwitter.com",
  "vxtwitter.com",
]);

const DIGITS_RE = /^[0-9]{1,32}$/;

export function classifyTwitterUrl(raw: string): TwitterUrlClassification {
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
      error:
        "Paste a full https://x.com/<user>/status/... or https://twitter.com/<user>/status/... link.",
    };
  }

  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return {
      kind: "invalid",
      label: "Unsupported protocol",
      valid: false,
      error: "Only http:// and https:// Twitter / X URLs are supported.",
    };
  }

  const host = parsed.hostname.toLowerCase();
  if (!ALLOWED_HOSTS.has(host)) {
    return {
      kind: "invalid",
      label: "Unsupported domain",
      valid: false,
      error: "Enter a twitter.com or x.com status URL.",
    };
  }

  const segments = parsed.pathname.split("/").filter(Boolean);
  if (
    segments.length >= 3 &&
    (segments[1] === "status" || segments[1] === "statuses") &&
    DIGITS_RE.test(segments[2])
  ) {
    return { kind: "status", label: "Post detected", valid: true };
  }

  if (
    segments.length >= 3 &&
    segments[0] === "i" &&
    segments[1] === "status" &&
    DIGITS_RE.test(segments[2])
  ) {
    return { kind: "status", label: "Post detected", valid: true };
  }

  if (
    segments.length >= 4 &&
    segments[0] === "i" &&
    segments[1] === "web" &&
    segments[2] === "status" &&
    DIGITS_RE.test(segments[3])
  ) {
    return { kind: "status", label: "Post detected", valid: true };
  }

  return {
    kind: "invalid",
    label: "Not a status link",
    valid: false,
    error: "Paste a direct Twitter / X status link (e.g. https://x.com/user/status/1234567890).",
  };
}

export function joinOutputDir(baseDir: string, ...parts: string[]): string {
  const cleanBase = baseDir.replace(/[\\/]+$/, "");
  return `${cleanBase}\\${parts.join("\\")}\\`;
}

export function twitterOutputDirPreview(
  baseOutputDir: string,
  format: TwitterFormat
): string {
  return joinOutputDir(baseOutputDir, "twitter", format);
}
