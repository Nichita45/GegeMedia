use crate::models::{ConversionProgressEvent, ConvertResult};
use crate::paths::{ensure_dir, platform_format_dir};
use crate::platforms::PlatformConverter;
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use url::Url;

pub const PLATFORM_KEY: &str = "tiktok";
const MP3_BITRATE: &str = "192K";
const EVENT_CHANNEL: &str = "tiktok-conversion-progress";

const FULL_HOSTS: [&str; 3] = ["tiktok.com", "www.tiktok.com", "m.tiktok.com"];
const SHORT_HOSTS: [&str; 2] = ["vm.tiktok.com", "vt.tiktok.com"];

const MARKER_TITLE: &str = "__MC_TT_TITLE__:";
const MARKER_FINAL_PATH: &str = "__MC_TT_FINAL_PATH__:";

/// Zero-sized handle implementing the shared `PlatformConverter` trait for TikTok.
pub struct TikTokPlatform;

impl PlatformConverter for TikTokPlatform {
    fn platform_key(&self) -> &'static str {
        PLATFORM_KEY
    }

    fn validate_url(&self, raw_url: &str) -> Result<String, String> {
        validate_tiktok_url(raw_url)
    }
}

/// Validates standard TikTok video links (`tiktok.com/@user/video/<id>`, `/t/<code>`, `/v/<id>`)
/// and short redirect links (`vm.tiktok.com/<code>`, `vt.tiktok.com/<code>`).
pub fn validate_tiktok_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a TikTok video URL.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid URL: URL cannot begin with a hyphen.".into());
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        "Invalid URL format. Paste a full https://www.tiktok.com/... or https://vm.tiktok.com/... link."
            .to_string()
    })?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// TikTok URLs are supported.".into());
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
        if let Some(code) = segments.first() {
            if is_valid_token(code) {
                return Ok(format!("https://{host}/{code}"));
            }
        }
        return Err("Short TikTok link is missing a video code.".into());
    }

    if FULL_HOSTS.contains(&host.as_str()) {
        // https://www.tiktok.com/@user/video/7123456789012345678
        if segments.len() >= 3
            && segments[0].starts_with('@')
            && segments[0].len() > 1
            && segments[1] == "video"
            && is_all_digits(segments[2])
        {
            return Ok(format!(
                "https://www.tiktok.com/{}/video/{}",
                segments[0], segments[2]
            ));
        }

        // https://www.tiktok.com/t/ZT8xxxxx/
        if segments.len() >= 2 && segments[0] == "t" && is_valid_token(segments[1]) {
            return Ok(format!("https://www.tiktok.com/t/{}", segments[1]));
        }

        // https://m.tiktok.com/v/7123456789012345678.html
        if segments.len() >= 2 && segments[0] == "v" {
            let id_stem = segments[1].trim_end_matches(".html");
            if is_all_digits(id_stem) {
                return Ok(format!("https://m.tiktok.com/v/{id_stem}.html"));
            }
        }

        return Err(
            "Paste a direct TikTok video link (e.g. tiktok.com/@user/video/..., vm.tiktok.com/..., or vt.tiktok.com/...)."
                .into(),
        );
    }

    Err("That domain is not a supported TikTok link.".into())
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

/// Downloads a TikTok video via `yt-dlp` and transcodes its audio to 192 kbps `.mp3` via `ffmpeg`.
pub async fn convert_to_mp3(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_tiktok_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp3"))?;
    let output_template = out_dir
        .join("%(uploader|tiktok).30s - %(title).75s [%(id)s].%(ext)s")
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
        "before_dl:__MC_TT_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_TT_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_tiktok_conversion(app, job_state, &out_dir, args, "Resolving TikTok link...").await
}

/// Downloads the clean original TikTok video stream directly via `yt-dlp` as `.mp4`.
pub async fn convert_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_tiktok_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp4"))?;
    let output_template = out_dir
        .join("%(uploader|tiktok).30s - %(title).75s [%(id)s].%(ext)s")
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
        "before_dl:__MC_TT_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_TT_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_tiktok_conversion(app, job_state, &out_dir, args, "Resolving TikTok link...").await
}

async fn run_tiktok_conversion(
    app: &AppHandle,
    job_state: &ActiveJobState,
    out_dir: &PathBuf,
    args: Vec<String>,
    initial_status: &str,
) -> Result<ConvertResult, String> {
    let (_guard, cancel_token) = job_state.begin_job()?;

    emit_progress(
        app,
        ConversionProgressEvent {
            stage: "resolving".into(),
            percent: None,
            speed: None,
            eta: None,
            status_line: initial_status.into(),
        },
    );

    let mut cmd = build_command("yt-dlp");
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Failed to start yt-dlp: {err}. Verify yt-dlp is on PATH."))?;
    job_state.set_pid(child.id());

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, mut rx) = mpsc::channel::<(bool, String)>(256);

    if let Some(out) = stdout {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(out);
            let mut buf = Vec::new();
            while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                let line = decode_output_bytes(&buf);
                buf.clear();
                if tx_out.send((false, line)).await.is_err() {
                    break;
                }
            }
        });
    }

    if let Some(err) = stderr {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(err);
            let mut buf = Vec::new();
            while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                let line = decode_output_bytes(&buf);
                buf.clear();
                if tx_err.send((true, line)).await.is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let mut title: Option<String> = None;
    let mut final_path: Option<String> = None;
    let mut already_existed = false;
    let mut last_stderr_lines: Vec<String> = Vec::new();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while let Some((is_stderr, line)) = rx.recv().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(t) = trimmed.strip_prefix(MARKER_TITLE) {
            title = Some(t.trim().to_string());
            continue;
        }

        if let Some(path) = trimmed.strip_prefix(MARKER_FINAL_PATH) {
            let clean = path.trim();
            if !clean.is_empty() {
                final_path = Some(clean.to_string());
            }
            continue;
        }

        if is_stderr {
            if last_stderr_lines.len() >= 12 {
                last_stderr_lines.remove(0);
            }
            last_stderr_lines.push(trimmed.to_string());
            continue;
        }

        if let Some(existing) = crate::platforms::youtube::parse_already_downloaded_path(trimmed) {
            already_existed = true;
            if final_path.is_none() {
                final_path = Some(existing);
            }
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "exists".into(),
                    percent: Some(100.0),
                    speed: None,
                    eta: None,
                    status_line: "File already exists in output folder.".into(),
                },
            );
            continue;
        }

        if let Some(extracted) = trimmed.strip_prefix("[ExtractAudio] Destination: ") {
            final_path = Some(extracted.trim().to_string());
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "converting".into(),
                    percent: Some(98.0),
                    speed: None,
                    eta: None,
                    status_line: "Encoding audio to MP3 (192 kbps)...".into(),
                },
            );
            continue;
        }

        if let Some(merged) = crate::platforms::youtube::parse_merger_destination(trimmed) {
            final_path = Some(merged);
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "converting".into(),
                    percent: Some(98.0),
                    speed: None,
                    eta: None,
                    status_line: "Saving MP4 container...".into(),
                },
            );
            continue;
        }

        if let Some(remuxed) = parse_remux_destination(trimmed) {
            final_path = Some(remuxed);
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "converting".into(),
                    percent: Some(98.0),
                    speed: None,
                    eta: None,
                    status_line: "Remuxing video to MP4...".into(),
                },
            );
            continue;
        }

        if let Some(progress) = crate::platforms::youtube::parse_download_progress(trimmed) {
            if last_emit.elapsed() >= Duration::from_millis(120) || progress.percent == Some(100.0) {
                emit_progress(app, progress);
                last_emit = Instant::now();
            }
            continue;
        }

        if trimmed.starts_with("[download] Destination:") {
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "downloading".into(),
                    percent: Some(0.0),
                    speed: None,
                    eta: None,
                    status_line: "Downloading TikTok stream...".into(),
                },
            );
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed while waiting for yt-dlp to exit: {err}"))?;
    job_state.set_pid(None);

    if cancel_token.load(Ordering::SeqCst) {
        return Err("Conversion cancelled.".into());
    }

    if !status.success() {
        let combined = last_stderr_lines.join("\n");
        return Err(humanize_tiktok_error(&combined, "TikTok download failed."));
    }

    let resolved_output = final_path.unwrap_or_else(|| out_dir.to_string_lossy().into_owned());
    Ok(ConvertResult {
        output_path: resolved_output,
        output_dir: out_dir.to_string_lossy().into_owned(),
        title,
        already_existed,
    })
}

fn parse_remux_destination(line: &str) -> Option<String> {
    let rest = line.strip_prefix("[VideoRemuxer] Remuxing video from ")?;
    let (_, dest) = rest.split_once(" to ")?;
    Some(dest.trim().trim_matches('"').to_string())
}

fn emit_progress(app: &AppHandle, event: ConversionProgressEvent) {
    let _ = app.emit(EVENT_CHANNEL, event);
}

/// Translates common TikTok / `yt-dlp` failures (anti-bot, CAPTCHA, IP block, private videos)
/// into readable messages.
pub fn humanize_tiktok_error(stderr: &str, fallback: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("captcha")
        || lower.contains("your ip address is blocked")
        || lower.contains("blocked from accessing this post")
        || lower.contains("unable to extract secondary user id")
    {
        return "TikTok blocked this request (anti-bot check or IP block). Update yt-dlp (yt-dlp -U), wait a moment, or try a different network/VPN.".into();
    }
    if lower.contains("http error 403") || lower.contains("status code 10204") {
        return "TikTok denied access (HTTP 403 / region or anti-bot restriction). Update yt-dlp or try again later.".into();
    }
    if lower.contains("private") || lower.contains("login required") || lower.contains("log in") {
        return "This TikTok video is private or requires login.".into();
    }
    if lower.contains("video not available")
        || lower.contains("has been removed")
        || lower.contains("not found")
        || lower.contains("status code 10216")
    {
        return "This TikTok video is unavailable or has been removed.".into();
    }
    if lower.contains("http error 429") || lower.contains("too many requests") {
        return "TikTok rate-limited requests (HTTP 429). Wait a moment before retrying.".into();
    }
    if lower.contains("no video formats found") {
        return "No downloadable video stream was found (this may be a photo slideshow or audio-only post).".into();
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
    fn validates_supported_tiktok_urls() {
        let standard =
            validate_tiktok_url("https://www.tiktok.com/@creator_name/video/7345678901234567890")
                .unwrap();
        assert_eq!(
            standard,
            "https://www.tiktok.com/@creator_name/video/7345678901234567890"
        );

        let vm = validate_tiktok_url("https://vm.tiktok.com/ZM6abc123/").unwrap();
        assert_eq!(vm, "https://vm.tiktok.com/ZM6abc123");

        let vt = validate_tiktok_url("https://vt.tiktok.com/ZS8xyz987/?_t=123").unwrap();
        assert_eq!(vt, "https://vt.tiktok.com/ZS8xyz987");

        let t_link = validate_tiktok_url("https://www.tiktok.com/t/ZT8abcDEF/").unwrap();
        assert_eq!(t_link, "https://www.tiktok.com/t/ZT8abcDEF");

        let mobile = validate_tiktok_url("https://m.tiktok.com/v/7345678901234567890.html").unwrap();
        assert_eq!(
            mobile,
            "https://m.tiktok.com/v/7345678901234567890.html"
        );
    }

    #[test]
    fn rejects_invalid_or_non_video_tiktok_urls() {
        assert!(validate_tiktok_url("").is_err());
        assert!(validate_tiktok_url("--exec whoami").is_err());
        assert!(validate_tiktok_url("https://www.tiktok.com/@creator_name").is_err());
        assert!(validate_tiktok_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
        assert!(validate_tiktok_url("https://vm.tiktok.com/").is_err());
        assert!(validate_tiktok_url("file:///C:/Windows/win.ini").is_err());
    }

    #[test]
    fn humanizes_tiktok_antibot_error() {
        let msg = humanize_tiktok_error(
            "ERROR: [TikTok] 123: Your IP address is blocked from accessing this post",
            "fallback",
        );
        assert!(msg.contains("anti-bot"));
    }
}
