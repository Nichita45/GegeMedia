use crate::models::ConvertResult;
use crate::paths::{ensure_dir, platform_format_dir};
use crate::platforms::direct::run_direct_conversion;
use crate::platforms::PlatformConverter;
use crate::process::ActiveJobState;
use std::path::Path;
use tauri::AppHandle;
use url::Url;

pub const PLATFORM_KEY: &str = "facebook";
const MP3_BITRATE: &str = "192K";
const EVENT_CHANNEL: &str = "facebook-conversion-progress";

const FULL_HOSTS: [&str; 4] = [
    "facebook.com",
    "www.facebook.com",
    "m.facebook.com",
    "web.facebook.com",
];
const SHORT_HOSTS: [&str; 2] = ["fb.watch", "www.fb.watch"];

const MARKER_TITLE: &str = "__MC_FB_TITLE__:";
const MARKER_FINAL_PATH: &str = "__MC_FB_FINAL_PATH__:";

/// Zero-sized handle implementing the shared `PlatformConverter` trait for Facebook.
#[allow(dead_code)]
pub struct FacebookPlatform;

impl PlatformConverter for FacebookPlatform {
    fn platform_key(&self) -> &'static str {
        PLATFORM_KEY
    }

    fn validate_url(&self, raw_url: &str) -> Result<String, String> {
        validate_facebook_url(raw_url)
    }
}

/// Validates public Facebook video & Reel links:
/// `facebook.com/watch/?v=...`, `facebook.com/.../videos/...`, `facebook.com/reel/...`,
/// `facebook.com/share/r|v/...`, and `fb.watch/...`.
pub fn validate_facebook_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a Facebook video or Reel URL.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid URL: URL cannot begin with a hyphen.".into());
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        "Invalid URL format. Paste a full https://www.facebook.com/... or https://fb.watch/... link."
            .to_string()
    })?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// Facebook URLs are supported.".into());
    }

    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    if SHORT_HOSTS.contains(&host.as_str()) {
        if let Some(token) = segments.first() {
            if is_valid_token(token) {
                return Ok(format!("https://fb.watch/{token}/"));
            }
        }
        return Err("Short fb.watch link is missing a video ID.".into());
    }

    if FULL_HOSTS.contains(&host.as_str()) {
        // https://www.facebook.com/watch/?v=1234567890 (or /watch/live/?v=...)
        if segments.first().copied() == Some("watch") {
            if let Some((_, v)) = parsed.query_pairs().find(|(k, _)| k == "v") {
                if is_all_digits(v.as_ref()) {
                    return Ok(format!("https://www.facebook.com/watch/?v={v}"));
                }
            }
            return Err("Facebook watch link is missing a valid v= video ID.".into());
        }

        // https://www.facebook.com/reel/1234567890
        if segments.len() >= 2 && segments[0] == "reel" && is_valid_token(segments[1]) {
            return Ok(format!("https://www.facebook.com/reel/{}/", segments[1]));
        }

        // https://www.facebook.com/<owner>/videos/<id> or /videos/<slug>/<id>
        if let Some(pos) = segments.iter().position(|&s| s == "videos") {
            let tail = &segments[pos + 1..];
            if let Some(id) = tail.iter().rev().find(|s| is_all_digits(s)) {
                let owner = if pos > 0 { segments[..pos].join("/") } else { String::new() };
                if owner.is_empty() {
                    return Ok(format!("https://www.facebook.com/watch/?v={id}"));
                }
                return Ok(format!("https://www.facebook.com/{owner}/videos/{id}/"));
            }
        }

        // https://www.facebook.com/share/r/<token> or /share/v/<token>
        if segments.len() >= 3
            && segments[0] == "share"
            && matches!(segments[1], "r" | "v")
            && is_valid_token(segments[2])
        {
            return Ok(format!(
                "https://www.facebook.com/share/{}/{}/",
                segments[1], segments[2]
            ));
        }

        return Err(
            "Paste a direct Facebook video or Reel link (watch/?v=..., .../videos/..., /reel/..., or fb.watch/...)."
                .into(),
        );
    }

    Err("That domain is not a supported Facebook link.".into())
}

fn is_valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_all_digits(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit())
}

/// Downloads a public Facebook video or Reel and extracts audio to 192 kbps `.mp3` via `ffmpeg`.
pub async fn convert_to_mp3(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_facebook_url(raw_url)?;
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
        "before_dl:__MC_FB_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_FB_FINAL_PATH__:%(filepath)s",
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
        "Resolving Facebook link...",
        humanize_facebook_error,
    )
    .await
}

/// Downloads a public Facebook video or Reel as MP4 (best available / `hd`).
pub async fn convert_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_facebook_url(raw_url)?;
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
        "bv*+ba/hd/best",
        "--merge-output-format",
        "mp4",
        "--remux-video",
        "mp4",
        "--print",
        "before_dl:__MC_FB_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_FB_FINAL_PATH__:%(filepath)s",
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
        "Resolving Facebook link...",
        humanize_facebook_error,
    )
    .await
}

/// Translates common Facebook / `yt-dlp` errors into clear, actionable messages.
pub fn humanize_facebook_error(stderr: &str, fallback: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("log in")
        || lower.contains("login")
        || lower.contains("registered users")
        || lower.contains("cannot parse data")
    {
        return "This Facebook post appears to require login or is restricted. Try a public video/Reel link, or update yt-dlp (yt-dlp -U).".into();
    }
    if lower.contains("private") || lower.contains("group") {
        return "This Facebook video is private or in a restricted group and cannot be downloaded without login.".into();
    }
    if lower.contains("http error 429") || lower.contains("too many requests") || lower.contains("rate limit") {
        return "Facebook rate-limited requests (HTTP 429). Wait a moment before retrying.".into();
    }
    if lower.contains("not available") || lower.contains("unsupported url") || lower.contains("removed") {
        return "This Facebook video or Reel is unavailable, removed, or not publicly accessible. Try updating yt-dlp (yt-dlp -U).".into();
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
    fn validates_supported_facebook_urls() {
        assert_eq!(
            validate_facebook_url("https://www.facebook.com/watch/?v=123456789012345").unwrap(),
            "https://www.facebook.com/watch/?v=123456789012345"
        );
        assert_eq!(
            validate_facebook_url("https://www.facebook.com/somepage/videos/987654321098765/")
                .unwrap(),
            "https://www.facebook.com/somepage/videos/987654321098765/"
        );
        assert_eq!(
            validate_facebook_url("https://www.facebook.com/reel/112233445566778").unwrap(),
            "https://www.facebook.com/reel/112233445566778/"
        );
        assert_eq!(
            validate_facebook_url("https://fb.watch/abc123XYZ_/").unwrap(),
            "https://fb.watch/abc123XYZ_/"
        );
    }

    #[test]
    fn rejects_invalid_facebook_urls() {
        assert!(validate_facebook_url("").is_err());
        assert!(validate_facebook_url("--exec whoami").is_err());
        assert!(validate_facebook_url("https://www.facebook.com/somepage").is_err());
        assert!(validate_facebook_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_facebook_url("https://fb.watch/").is_err());
    }

    #[test]
    fn humanizes_login_gated_facebook_error() {
        let msg = humanize_facebook_error(
            "ERROR: [facebook] 123: This video is only available for registered users",
            "fallback",
        );
        assert!(msg.contains("public video/Reel link"));
    }
}
