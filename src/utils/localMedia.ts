import type { LocalMediaCategory } from "../types/converter";

export const VIDEO_INPUT_EXTS = ["mp4", "mkv", "mov", "webm", "avi"] as const;
export const VIDEO_TARGET_EXTS = ["mp4", "mkv", "mov", "webm"] as const;
export const AUDIO_EXTS = ["mp3", "wav", "flac", "m4a", "ogg"] as const;
export const IMAGE_EXTS = [
  "png",
  "jpg",
  "jpeg",
  "webp",
  "gif",
  "bmp",
  "tiff",
  "ico",
  "avif",
] as const;

export const ALL_LOCAL_EXTENSIONS: readonly string[] = [
  ...VIDEO_INPUT_EXTS,
  ...AUDIO_EXTS,
  ...IMAGE_EXTS,
];

const LOSSY_IMAGE_TARGETS = new Set(["jpg", "jpeg", "webp", "avif"]);

export function getTargetFormats(
  category: LocalMediaCategory,
  inputExt: string
): string[] {
  const lower = inputExt.toLowerCase();
  if (category === "video") {
    return [...VIDEO_TARGET_EXTS, ...AUDIO_EXTS].filter((ext) => ext !== lower);
  }
  if (category === "audio") {
    return [...AUDIO_EXTS].filter((ext) => ext !== lower);
  }
  return [...IMAGE_EXTS].filter((ext) => ext !== lower);
}

export function isAudioExtension(ext: string): boolean {
  return (AUDIO_EXTS as readonly string[]).includes(ext.toLowerCase());
}

export function isLossyImageTarget(ext: string): boolean {
  return LOSSY_IMAGE_TARGETS.has(ext.toLowerCase());
}

export function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function localOutputDirPreview(
  baseOutputDir: string,
  targetExt: string
): string {
  const cleanBase = baseOutputDir.replace(/[\\/]+$/, "");
  const clean = targetExt.trim().toLowerCase() || "<format>";
  return `${cleanBase}\\local\\${clean}\\`;
}

export function categoryLabel(category: LocalMediaCategory): string {
  switch (category) {
    case "video":
      return "Video";
    case "audio":
      return "Audio";
    case "image":
      return "Image";
  }
}
