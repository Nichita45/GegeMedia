import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  ConversionProgressEvent,
  ConvertResult,
  CutterVideoInfo,
  DependencyStatus,
  LocalConvertRequest,
  LocalConvertResult,
  LocalFileInfo,
  PlaylistConvertRequest,
  PlaylistPreview,
  PlaylistProgressEvent,
  PlaylistSummary,
  VideoCutRequest,
  VideoGifRequest,
  VideoInfo,
} from "../types/converter";

export function isTauriEnvironment(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

function ensureTauri(): void {
  if (!isTauriEnvironment()) {
    throw new Error(
      "Tauri desktop runtime is not active. Launch GegeMedia.exe or run 'npm run tauri dev'."
    );
  }
}

export async function checkDependencies(): Promise<DependencyStatus> {
  ensureTauri();
  return invoke<DependencyStatus>("check_dependencies");
}

export async function getSettings(): Promise<AppSettings> {
  ensureTauri();
  return invoke<AppSettings>("get_settings");
}

export async function setOutputDirectory(path: string): Promise<AppSettings> {
  ensureTauri();
  return invoke<AppSettings>("set_output_directory", { path });
}

export async function resetOutputDirectory(): Promise<AppSettings> {
  ensureTauri();
  return invoke<AppSettings>("reset_output_directory");
}

export async function getVideoInfo(url: string): Promise<VideoInfo> {
  ensureTauri();
  return invoke<VideoInfo>("get_video_info", { url });
}

export async function getPlaylistPreview(
  url: string,
  format: string
): Promise<PlaylistPreview> {
  ensureTauri();
  return invoke<PlaylistPreview>("get_playlist_preview", { url, format });
}

export async function convertToMp3(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_to_mp3", { url });
}

export async function convertToMp4(
  url: string,
  maxHeight: number,
  isVertical: boolean
): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_to_mp4", {
    url,
    maxHeight,
    isVertical,
  });
}

export async function convertPlaylist(
  request: PlaylistConvertRequest
): Promise<PlaylistSummary> {
  ensureTauri();
  return invoke<PlaylistSummary>("convert_playlist", { request });
}

export async function convertTikTokToMp3(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_tiktok_to_mp3", { url });
}

export async function convertTikTokToMp4(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_tiktok_to_mp4", { url });
}

export async function convertFacebookToMp3(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_facebook_to_mp3", { url });
}

export async function convertFacebookToMp4(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_facebook_to_mp4", { url });
}

export async function convertInstagramToMp3(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_instagram_to_mp3", { url });
}

export async function convertInstagramToMp4(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_instagram_to_mp4", { url });
}

export async function convertTwitterToMp4(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_twitter_to_mp4", { url });
}

export async function convertTwitterToGif(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_twitter_to_gif", { url });
}

export async function convertTwitterToMp3(url: string): Promise<ConvertResult> {
  ensureTauri();
  return invoke<ConvertResult>("convert_twitter_to_mp3", { url });
}

export async function inspectLocalFile(path: string): Promise<LocalFileInfo> {
  ensureTauri();
  return invoke<LocalFileInfo>("inspect_local_file", { path });
}

export async function convertLocalFile(
  request: LocalConvertRequest
): Promise<LocalConvertResult> {
  ensureTauri();
  return invoke<LocalConvertResult>("convert_local_file", { request });
}

export async function inspectCutterVideo(path: string): Promise<CutterVideoInfo> {
  ensureTauri();
  return invoke<CutterVideoInfo>("inspect_cutter_video", { path });
}

export async function cutVideoToMp4(
  request: VideoCutRequest
): Promise<LocalConvertResult> {
  ensureTauri();
  return invoke<LocalConvertResult>("cut_video_to_mp4", { request });
}

export async function cutVideoToGif(
  request: VideoGifRequest
): Promise<LocalConvertResult> {
  ensureTauri();
  return invoke<LocalConvertResult>("cut_video_to_gif", { request });
}

export async function cancelConversion(): Promise<boolean> {
  ensureTauri();
  return invoke<boolean>("cancel_conversion");
}

export async function openOutputFolder(path: string): Promise<void> {
  ensureTauri();
  return invoke<void>("open_output_folder", { path });
}

export async function onConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onTikTokConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("tiktok-conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onFacebookConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("facebook-conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onInstagramConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("instagram-conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onTwitterConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("twitter-conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onLocalConversionProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("local-conversion-progress", (e) =>
    handler(e.payload)
  );
}

export async function onCutterProgress(
  handler: (event: ConversionProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<ConversionProgressEvent>("cutter-progress", (e) =>
    handler(e.payload)
  );
}

export async function onPlaylistProgress(
  handler: (event: PlaylistProgressEvent) => void
): Promise<UnlistenFn> {
  if (!isTauriEnvironment()) return () => {};
  return listen<PlaylistProgressEvent>("playlist-progress", (e) =>
    handler(e.payload)
  );
}
