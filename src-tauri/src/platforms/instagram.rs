use crate::models::ConvertResult;
use crate::paths::{ensure_dir, platform_format_dir};
use crate::platforms::direct::run_direct_conversion;
use crate::platforms::PlatformConverter;
use crate::process::ActiveJobState;
use std::path::Path;
use tauri::AppHandle;
use url::Url;

pub const PLATFORM_KEY: &str = "instagram";
const MP3_BITRATE: &str = "192K";
const EVENT_CHANNEL: &str = "instagram-conversion-progress";

const ALLOWED_HOSTS: [&str; 3] = ["instagram.com", "www.instagram.com", "m.instagram.com"];

const MARKER_TITLE: &str = "__MC_IG_TITLE__:";
const MARKER_FINAL_PATH: &str = "__MC_IG_FINAL_PATH__:";

/// Zero-sized handle implementing the shared `PlatformConverter` trait for Instagram.
#[allow(dead_code)]
pub struct InstagramPlatform;

impl PlatformConverter for InstagramPlatform {
    fn platform_key(&self) -> &'static str {
        PLATFORM_KEY
    }

    fn validate_url(&self, raw_url: &str) -> Result<String, String> {
        validate_instagram_url(raw_url)
    }
}

/// Validates public Instagram Reel & post links:
/// `instagram.com/reel/<id>`, `instagram.com/reels/<id>`, and `instagram.com/p/<id>`
/// (with optional username prefix, e.g. `instagram.com/<user>/reel/<id>`).
pub fn validate_instagram_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter an Instagram Reel or post URL.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid URL: URL cannot begin with a hyphen.".into());
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        "Invalid URL format. Paste a full https://www.instagram.com/reel/... link.".to_string()
    })?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// Instagram URLs are supported.".into());
    }

    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();

    if !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err("That domain is not a supported Instagram link.".into());
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    // /reel/<code>, /reels/<code>, or /p/<code>
    if segments.len() >= 2
        && matches!(segments[0], "reel" | "reels" | "p")
        && is_valid_shortcode(segments[1])
    {
        return Ok(format!(
            "https://www.instagram.com/{}/{}/",
            segments[0], segments[1]
        ));
    }

    // /<username>/reel/<code>, /<username>/reels/<code>, or /<username>/p/<code>
    if segments.len() >= 3
        && matches!(segments[1], "reel" | "reels" | "p")
        && is_valid_shortcode(segments[2])
    {
        return Ok(format!(
            "https://www.instagram.com/{}/{}/",
            segments[1], segments[2]
        ));
    }

    Err(
        "Paste a direct Instagram Reel or post link (instagram.com/reel/..., /reels/..., or /p/...)."
            .into(),
    )
}

fn is_valid_shortcode(value: &str) -> bool {
    value.len() >= 4
        && value.len() <= 64
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Downloads a public Instagram Reel/post and extracts audio to 192 kbps `.mp3` via `ffmpeg`.
pub async fn convert_to_mp3(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_instagram_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp3"))?;
    let output_template = out_dir
        .join("%(title).150B [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-x",
        "--audio-format",
        "mp3",
        "--audio-quality",
        MP3_BITRATE,
        "--print",
        "before_dl:__MC_IG_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_IG_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_direct_conversion(
        app,
        job_state,
        &out_dir,
        args,
        EVENT_CHANNEL,
        MARKER_TITLE,
        MARKER_FINAL_PATH,
        "Resolving Instagram link...",
        humanize_instagram_error,
    )
    .await
}

/// Downloads a public Instagram Reel/post as MP4.
pub async fn convert_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_instagram_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp4"))?;
    let output_template = out_dir
        .join("%(title).150B [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-f",
        "bv*+ba/b",
        "--merge-output-format",
        "mp4",
        "--remux-video",
        "mp4",
        "--print",
        "before_dl:__MC_IG_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_IG_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_direct_conversion(
        app,
        job_state,
        &out_dir,
        args,
        EVENT_CHANNEL,
        MARKER_TITLE,
        MARKER_FINAL_PATH,
        "Resolving Instagram link...",
        humanize_instagram_error,
    )
    .await
}

/// Translates common Instagram / `yt-dlp` errors (login wall, rate limits, private posts)
/// into readable messages.
pub fn humanize_instagram_error(stderr: &str, fallback: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("rate-limit reached")
        || lower.contains("http error 429")
        || lower.contains("too many requests")
        || lower.contains("please wait a few minutes")
    {
        return "Instagram rate-limited this request. Wait a few minutes before retrying, or update yt-dlp (yt-dlp -U).".into();
    }
    if lower.contains("login required")
        || lower.contains("requested content is not available")
        || lower.contains("empty media response")
        || lower.contains("checkpoint_required")
        || lower.contains("http error 401")
        || lower.contains("http error 403")
    {
        return "Instagram blocked this post (login required or private account). Use a public Reel/post link, or update yt-dlp (yt-dlp -U).".into();
    }
    if lower.contains("no video formats found") {
        return "No downloadable video stream was found (this post may contain only photos).".into();
    }

    let first_error = stderr
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("ERROR:"))
        .map(|line| line.trim_start_matches("ERROR:").trim().to_string());

    if let Some(msg) = first_error {
        if !msg.is_empty() {
            return msg;
        }
    }

    let trimmed = stderr.trim();
    if !trimmed.is_empty() {
        return trimmed.lines().last().unwrap_or(fallback).to_string();
    }
    fallback.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_supported_instagram_urls() {
        assert_eq!(
            validate_instagram_url("https://www.instagram.com/reel/C8abcDEF123/?igsh=xyz")
                .unwrap(),
            "https://www.instagram.com/reel/C8abcDEF123/"
        );
        assert_eq!(
            validate_instagram_url("https://instagram.com/reels/C8abcDEF123/").unwrap(),
            "https://www.instagram.com/reels/C8abcDEF123/"
        );
        assert_eq!(
            validate_instagram_url("https://www.instagram.com/p/C8xyz789_-a/").unwrap(),
            "https://www.instagram.com/p/C8xyz789_-a/"
        );
        assert_eq!(
            validate_instagram_url("https://www.instagram.com/someuser/reel/C8abcDEF123/").unwrap(),
            "https://www.instagram.com/reel/C8abcDEF123/"
        );
    }

    #[test]
    fn rejects_invalid_instagram_urls() {
        assert!(validate_instagram_url("").is_err());
        assert!(validate_instagram_url("--exec whoami").is_err());
        assert!(validate_instagram_url("https://www.instagram.com/someuser/").is_err());
        assert!(validate_instagram_url("https://www.tiktok.com/@a/video/123").is_err());
        assert!(validate_instagram_url("https://www.instagram.com/reel/ab").is_err());
    }

    #[test]
    fn humanizes_instagram_login_and_rate_limit_errors() {
        let login = humanize_instagram_error(
            "ERROR: [Instagram] C8abc: Instagram sent an empty media response.",
            "fallback",
        );
        assert!(login.contains("public Reel/post link"));

        let rate = humanize_instagram_error(
            "ERROR: [Instagram] C8abc: Requested content is not available, rate-limit reached",
            "fallback",
        );
        assert!(rate.contains("rate-limited"));
    }
}
