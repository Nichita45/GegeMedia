export type OutputFormat = "mp3" | "mp4";

export type ResolutionHeight = 144 | 240 | 360 | 480 | 720 | 1080;

export const RESOLUTION_HEIGHTS: readonly ResolutionHeight[] = [
  144, 240, 360, 480, 720, 1080,
];

export interface ToolCheck {
  installed: boolean;
  version: string | null;
  error: string | null;
}

export interface DependencyStatus {
  ytDlp: ToolCheck;
  ffmpeg: ToolCheck;
  allReady: boolean;
}

export interface ResolutionOption {
  height: number;
  label: string;
  available: boolean;
}

export interface VideoInfo {
  title: string;
  videoId: string;
  uploader: string | null;
  durationSeconds: number | null;
  thumbnail: string | null;
  isVertical: boolean;
  resolutions: ResolutionOption[];
  defaultHeight: number;
}

export interface PlaylistPreview {
  playlistId: string;
  title: string;
  totalItems: number;
  outputDir: string;
}

export interface ConvertResult {
  outputPath: string;
  outputDir: string;
  title: string | null;
  alreadyExisted: boolean;
}

export interface ConversionProgressEvent {
  stage: string;
  percent: number | null;
  speed: string | null;
  eta: string | null;
  statusLine: string;
}

export type PlaylistItemStatus =
  | "downloading"
  | "downloaded"
  | "skipped"
  | "failed";

export interface PlaylistProgressEvent {
  currentIndex: number;
  totalItems: number;
  videoId: string | null;
  title: string;
  status: PlaylistItemStatus;
  percent: number | null;
  message: string;
}

export interface PlaylistItemRecord {
  index: number | null;
  videoId: string | null;
  title: string;
  url: string | null;
  outputPath: string | null;
  reason: string | null;
}

export interface PlaylistSummary {
  playlistTitle: string;
  playlistId: string;
  outputDir: string;
  archivePath: string;
  totalItems: number;
  succeeded: PlaylistItemRecord[];
  skipped: PlaylistItemRecord[];
  failed: PlaylistItemRecord[];
  cancelled: boolean;
  exitError: string | null;
}

export interface PlaylistConvertRequest {
  url: string;
  format: OutputFormat;
  maxHeight?: number;
  minSleepSeconds?: number;
  maxSleepSeconds?: number;
  restrictFilenames?: boolean;
}

export type LocalMediaCategory = "video" | "audio" | "image";

export interface LocalFileInfo {
  path: string;
  fileName: string;
  stem: string;
  extension: string;
  sizeBytes: number;
  category: LocalMediaCategory;
}

export interface LocalConvertRequest {
  inputPath: string;
  targetFormat: string;
  fastStreamCopy: boolean;
  quality?: number;
}

export interface LocalConvertResult {
  outputPath: string;
  outputDir: string;
  method: string;
}

export type TwitterFormat = "mp4" | "gif" | "mp3";

export interface AppSettings {
  baseOutputDir: string;
  defaultOutputDir: string;
}

export interface CutterVideoInfo {
  path: string;
  fileName: string;
  stem: string;
  extension: string;
  sizeBytes: number;
  durationSeconds: number;
  width: number | null;
  height: number | null;
}

export interface VideoCutRequest {
  inputPath: string;
  startSeconds: number;
  endSeconds: number;
  fastCopy: boolean;
}

export interface VideoGifRequest {
  inputPath: string;
  startSeconds: number;
  endSeconds: number;
  width?: number;
  fps?: number;
}
