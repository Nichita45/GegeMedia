use crate::config::AppConfigState;
use crate::models::{
    AppSettings, ConvertResult, CutterVideoInfo, DependencyStatus, LocalConvertRequest,
    LocalConvertResult, LocalFileInfo, PlaylistConvertRequest, PlaylistPreview, PlaylistSummary,
    VideoCutRequest, VideoGifRequest, VideoInfo,
};
use crate::paths::resolve_openable_dir;
use crate::platforms::{cutter, facebook, instagram, local, tiktok, twitter, youtube};
use crate::process::{build_command, ActiveJobState};
use tauri::{AppHandle, State};

/// Pre-flight check verifying `yt-dlp` and `ffmpeg` exist on `PATH`.
#[tauri::command]
pub async fn check_dependencies() -> DependencyStatus {
    youtube::check_dependencies().await
}

/// Returns active and default output directory settings.
#[tauri::command]
pub fn get_settings(config: State<'_, AppConfigState>) -> AppSettings {
    config.get_settings()
}

/// Validates, creates, and persists a new base output directory.
#[tauri::command]
pub fn set_output_directory(
    config: State<'_, AppConfigState>,
    path: String,
) -> Result<AppSettings, String> {
    config.set_base_dir(&path)
}

/// Resets the base output directory back to the machine's smart default.
#[tauri::command]
pub fn reset_output_directory(config: State<'_, AppConfigState>) -> Result<AppSettings, String> {
    config.reset_base_dir()
}

/// Fetches metadata and available 144p-1080p MP4 resolutions for a single YouTube video or Short.
#[tauri::command]
pub async fn get_video_info(url: String) -> Result<VideoInfo, String> {
    youtube::get_video_info(&url).await
}

/// Fetches lightweight playlist title, item count, and output path without downloading items.
#[tauri::command]
pub async fn get_playlist_preview(
    config: State<'_, AppConfigState>,
    url: String,
    format: String,
) -> Result<PlaylistPreview, String> {
    let base_dir = config.get_base_dir();
    youtube::get_playlist_preview(&base_dir, &url, &format).await
}

/// Downloads a single YouTube video or Short and converts its audio to MP3 at 192 kbps.
#[tauri::command]
pub async fn convert_to_mp3(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    youtube::convert_to_mp3(&app, &job_state, &base_dir, &url).await
}

/// Downloads a single YouTube video or Short capped at `max_height` (144..=1080) as MP4.
#[tauri::command]
pub async fn convert_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
    max_height: u32,
    is_vertical: bool,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    youtube::convert_to_mp4(&app, &job_state, &base_dir, &url, max_height, is_vertical).await
}

/// Downloads an entire YouTube playlist with resume archive, polite sleep, and live progress events.
#[tauri::command]
pub async fn convert_playlist(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    request: PlaylistConvertRequest,
) -> Result<PlaylistSummary, String> {
    let base_dir = config.get_base_dir();
    youtube::convert_playlist(&app, &job_state, &base_dir, request).await
}

/// Downloads a TikTok video and converts its audio to MP3 at 192 kbps.
#[tauri::command]
pub async fn convert_tiktok_to_mp3(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    tiktok::convert_to_mp3(&app, &job_state, &base_dir, &url).await
}

/// Downloads the clean original TikTok video stream directly via `yt-dlp` as MP4.
#[tauri::command]
pub async fn convert_tiktok_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    tiktok::convert_to_mp4(&app, &job_state, &base_dir, &url).await
}

/// Downloads a public Facebook video or Reel and converts its audio to MP3 at 192 kbps.
#[tauri::command]
pub async fn convert_facebook_to_mp3(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    facebook::convert_to_mp3(&app, &job_state, &base_dir, &url).await
}

/// Downloads a public Facebook video or Reel as MP4 (best available / hd).
#[tauri::command]
pub async fn convert_facebook_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    facebook::convert_to_mp4(&app, &job_state, &base_dir, &url).await
}

/// Downloads a public Instagram Reel or post and converts its audio to MP3 at 192 kbps.
#[tauri::command]
pub async fn convert_instagram_to_mp3(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    instagram::convert_to_mp3(&app, &job_state, &base_dir, &url).await
}

/// Downloads a public Instagram Reel or post as MP4.
#[tauri::command]
pub async fn convert_instagram_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    instagram::convert_to_mp4(&app, &job_state, &base_dir, &url).await
}

/// Downloads a Twitter / X video or GIF as MP4.
#[tauri::command]
pub async fn convert_twitter_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    twitter::convert_to_mp4(&app, &job_state, &base_dir, &url).await
}

/// Downloads a Twitter / X video or looping GIF and converts it to a real animated GIF.
#[tauri::command]
pub async fn convert_twitter_to_gif(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    twitter::convert_to_gif(&app, &job_state, &base_dir, &url).await
}

/// Downloads a Twitter / X video and extracts audio to 192 kbps MP3.
#[tauri::command]
pub async fn convert_twitter_to_mp3(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    url: String,
) -> Result<ConvertResult, String> {
    let base_dir = config.get_base_dir();
    twitter::convert_to_mp3(&app, &job_state, &base_dir, &url).await
}

/// Validates a local video, audio, or image file and returns its metadata.
#[tauri::command]
pub fn inspect_local_file(path: String) -> Result<LocalFileInfo, String> {
    local::inspect_local_file(&path)
}

/// Converts a local media file via `ffmpeg` (video/audio) or the native Rust `image` crate (images).
#[tauri::command]
pub async fn convert_local_file(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    request: LocalConvertRequest,
) -> Result<LocalConvertResult, String> {
    let base_dir = config.get_base_dir();
    local::convert_local_file(&app, &job_state, &base_dir, request).await
}

/// Inspects a local video file for the Video Cutter tab via `ffprobe`.
#[tauri::command]
pub async fn inspect_cutter_video(path: String) -> Result<CutterVideoInfo, String> {
    cutter::inspect_cutter_video(&path).await
}

/// Cuts a selected time range from a local video into `.mp4`.
#[tauri::command]
pub async fn cut_video_to_mp4(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    request: VideoCutRequest,
) -> Result<LocalConvertResult, String> {
    let base_dir = config.get_base_dir();
    cutter::cut_video_to_mp4(&app, &job_state, &base_dir, request).await
}

/// Exports a selected time range from a local video as an animated `.gif`.
#[tauri::command]
pub async fn cut_video_to_gif(
    app: AppHandle,
    job_state: State<'_, ActiveJobState>,
    config: State<'_, AppConfigState>,
    request: VideoGifRequest,
) -> Result<LocalConvertResult, String> {
    let base_dir = config.get_base_dir();
    cutter::cut_video_to_gif(&app, &job_state, &base_dir, request).await
}

/// Signals cancellation and terminates the active `yt-dlp` / `ffmpeg` process tree.
#[tauri::command]
pub fn cancel_conversion(job_state: State<'_, ActiveJobState>) -> Result<bool, String> {
    job_state.cancel_active()
}

/// Opens a folder inside the configured base output directory in Windows Explorer.
#[tauri::command]
pub async fn open_output_folder(
    config: State<'_, AppConfigState>,
    path: String,
) -> Result<(), String> {
    let base_dir = config.get_base_dir();
    let safe_dir = resolve_openable_dir(&base_dir, &path)?;

    #[cfg(target_os = "windows")]
    {
        build_command("explorer")
            .arg(&safe_dir)
            .spawn()
            .map_err(|err| format!("Failed to open Explorer: {err}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        build_command("xdg-open")
            .arg(&safe_dir)
            .spawn()
            .map_err(|err| format!("Failed to open folder: {err}"))?;
        Ok(())
    }
}
