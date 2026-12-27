use serde::{Deserialize, Serialize};

/// Health status of a single external CLI dependency (yt-dlp or ffmpeg).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCheck {
    pub installed: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

/// Combined pre-flight dependency check returned to the frontend on startup.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyStatus {
    pub yt_dlp: ToolCheck,
    pub ffmpeg: ToolCheck,
    pub all_ready: bool,
}

/// Classification of a validated YouTube URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UrlKind {
    SingleVideo,
    Playlist,
    VideoInPlaylist,
}

/// Normalized result of parsing and validating a YouTube URL.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedYouTubeUrl {
    pub kind: UrlKind,
    pub normalized_url: String,
    pub video_id: Option<String>,
    pub playlist_id: Option<String>,
}

/// Single resolution rung in the 144p-1080p MP4 picker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionOption {
    pub height: u32,
    pub label: String,
    pub available: bool,
}

/// Metadata returned for a single YouTube video or Short.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub title: String,
    pub video_id: String,
    pub uploader: Option<String>,
    pub duration_seconds: Option<u64>,
    pub thumbnail: Option<String>,
    pub is_vertical: bool,
    pub resolutions: Vec<ResolutionOption>,
    pub default_height: u32,
}

/// Lightweight playlist metadata preview fetched via --flat-playlist.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistPreview {
    pub playlist_id: String,
    pub title: String,
    pub total_items: usize,
    pub output_dir: String,
}

/// Result returned after a single-video MP3 or MP4 conversion finishes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertResult {
    pub output_path: String,
    pub output_dir: String,
    pub title: Option<String>,
    pub already_existed: bool,
}

/// Progress event emitted on the "conversion-progress" channel for single videos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionProgressEvent {
    pub stage: String,
    pub percent: Option<f64>,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub status_line: String,
}

/// Per-item status for playlist progress updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaylistItemStatus {
    Downloading,
    Downloaded,
    Skipped,
    Failed,
}

/// Progress event emitted on the "playlist-progress" channel during playlist runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistProgressEvent {
    pub current_index: usize,
    pub total_items: usize,
    pub video_id: Option<String>,
    pub title: String,
    pub status: PlaylistItemStatus,
    pub percent: Option<f64>,
    pub message: String,
}

/// Detailed record for a single playlist item in the final summary log.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItemRecord {
    pub index: Option<usize>,
    pub video_id: Option<String>,
    pub title: String,
    pub url: Option<String>,
    pub output_path: Option<String>,
    pub reason: Option<String>,
}

/// End-of-run summary returned after a playlist conversion finishes or is cancelled.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub playlist_title: String,
    pub playlist_id: String,
    pub output_dir: String,
    pub archive_path: String,
    pub total_items: usize,
    pub succeeded: Vec<PlaylistItemRecord>,
    pub skipped: Vec<PlaylistItemRecord>,
    pub failed: Vec<PlaylistItemRecord>,
    pub cancelled: bool,
    pub exit_error: Option<String>,
}

/// Request payload for converting an entire YouTube playlist.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistConvertRequest {
    pub url: String,
    pub format: String,
    pub max_height: Option<u32>,
    pub min_sleep_seconds: Option<u32>,
    pub max_sleep_seconds: Option<u32>,
    pub restrict_filenames: Option<bool>,
}

/// Media category detected for a local file in the Local Converter tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalMediaCategory {
    Video,
    Audio,
    Image,
}

/// File metadata displayed after picking or dropping a local file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileInfo {
    pub path: String,
    pub file_name: String,
    pub stem: String,
    pub extension: String,
    pub size_bytes: u64,
    pub category: LocalMediaCategory,
}

/// Request payload for converting a local video, audio, or image file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalConvertRequest {
    pub input_path: String,
    pub target_format: String,
    pub fast_stream_copy: bool,
    pub quality: Option<u8>,
}

/// Result returned after a local file conversion finishes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalConvertResult {
    pub output_path: String,
    pub output_dir: String,
    pub method: String,
}

/// Persisted application settings returned to the frontend Settings tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub base_output_dir: String,
    pub default_output_dir: String,
}

/// Metadata probed for a local video loaded in the Video Cutter tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutterVideoInfo {
    pub path: String,
    pub file_name: String,
    pub stem: String,
    pub extension: String,
    pub size_bytes: u64,
    pub duration_seconds: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Request payload for trimming a video range to MP4.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoCutRequest {
    pub input_path: String,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub fast_copy: bool,
}

/// Request payload for exporting a trimmed video range as an animated GIF.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoGifRequest {
    pub input_path: String,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub width: Option<u32>,
    pub fps: Option<u32>,
}
