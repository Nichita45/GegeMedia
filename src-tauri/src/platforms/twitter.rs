use crate::models::{ConversionProgressEvent, ConvertResult};
use crate::paths::{ensure_dir, platform_format_dir, unique_output_path};
use crate::platforms::direct::run_direct_conversion;
use crate::platforms::PlatformConverter;
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use url::Url;

pub const PLATFORM_KEY: &str = "twitter";
const MP3_BITRATE: &str = "192K";
const EVENT_CHANNEL: &str = "twitter-conversion-progress";

const ALLOWED_HOSTS: [&str; 8] = [
    "twitter.com",
    "www.twitter.com",
    "mobile.twitter.com",
    "x.com",
    "www.x.com",
    "mobile.x.com",
    "fxtwitter.com",
    "vxtwitter.com",
];

const MARKER_TITLE: &str = "__MC_TW_TITLE__:";
const MARKER_FINAL_PATH: &str = "__MC_TW_FINAL_PATH__:";

/// Zero-sized handle implementing the shared `PlatformConverter` trait for Twitter / X.
#[allow(dead_code)]
pub struct TwitterPlatform;

impl PlatformConverter for TwitterPlatform {
    fn platform_key(&self) -> &'static str {
        PLATFORM_KEY
    }

    fn validate_url(&self, raw_url: &str) -> Result<String, String> {
        validate_twitter_url(raw_url)
    }
}

/// Validates standard Twitter / X post URLs containing videos or GIFs:
/// `twitter.com/<user>/status/<id>`, `x.com/<user>/status/<id>`, `/i/status/<id>`,
/// `/i/web/status/<id>`, plus `fxtwitter.com` / `vxtwitter.com`.
pub fn validate_twitter_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a Twitter / X post URL.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid URL: URL cannot begin with a hyphen.".into());
    }

    let parsed = Url::parse(trimmed).map_err(|_| {
        "Invalid URL format. Paste a full https://x.com/<user>/status/... or https://twitter.com/<user>/status/... link."
            .to_string()
    })?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// Twitter / X URLs are supported.".into());
    }

    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();

    if !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err("That domain is not a supported Twitter / X link.".into());
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    // /<user>/status/<id> or /<user>/statuses/<id>
    if segments.len() >= 3
        && matches!(segments[1], "status" | "statuses")
        && is_all_digits(segments[2])
    {
        return Ok(format!(
            "https://x.com/{}/status/{}",
            segments[0], segments[2]
        ));
    }

    // /i/status/<id>
    if segments.len() >= 3 && segments[0] == "i" && segments[1] == "status" && is_all_digits(segments[2]) {
        return Ok(format!("https://x.com/i/status/{}", segments[2]));
    }

    // /i/web/status/<id>
    if segments.len() >= 4
        && segments[0] == "i"
        && segments[1] == "web"
        && segments[2] == "status"
        && is_all_digits(segments[3])
    {
        return Ok(format!("https://x.com/i/status/{}", segments[3]));
    }

    Err(
        "Paste a direct Twitter / X status link (e.g. https://x.com/user/status/1234567890)."
            .into(),
    )
}

fn is_all_digits(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit())
}

/// Downloads a Twitter / X video or looping GIF as best-quality MP4.
pub async fn convert_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_twitter_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp4"))?;
    let output_template = out_dir
        .join("%(title).120B [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--retries",
        "3",
        "--fragment-retries",
        "3",
        "--extractor-retries",
        "3",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-f",
        "bv*+ba/b",
        "-S",
        "res,proto:https,ext:mp4:m4a",
        "--merge-output-format",
        "mp4",
        "--remux-video",
        "mp4",
        "--print",
        "before_dl:__MC_TW_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_TW_FINAL_PATH__:%(filepath)s",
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
        "Resolving Twitter / X link...",
        humanize_twitter_error,
    )
    .await
}

/// Downloads a Twitter / X video and extracts audio to 192 kbps MP3 via `ffmpeg`.
pub async fn convert_to_mp3(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_twitter_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp3"))?;
    let output_template = out_dir
        .join("%(title).120B [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--retries",
        "3",
        "--fragment-retries",
        "3",
        "--extractor-retries",
        "3",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-x",
        "--audio-format",
        "mp3",
        "--audio-quality",
        MP3_BITRATE,
        "--print",
        "before_dl:__MC_TW_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_TW_FINAL_PATH__:%(filepath)s",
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
        "Resolving Twitter / X link...",
        humanize_twitter_error,
    )
    .await
}

/// RAII cleanup helper for temporary download staging directories.
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Downloads a Twitter / X video or looping GIF MP4 to a temp folder, then converts it
/// to a real animated `.gif` using `ffmpeg` palettegen/paletteuse.
pub async fn convert_to_gif(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let target_url = validate_twitter_url(raw_url)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "gif"))?;

    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let staging_dir = std::env::temp_dir().join(format!("gegemedia_tw_gif_{nonce}"));
    ensure_dir(&staging_dir)?;
    let _cleanup = TempDirGuard(staging_dir.clone());

    let stage_template = staging_dir
        .join("%(title).120B [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--retries",
        "3",
        "--fragment-retries",
        "3",
        "--extractor-retries",
        "3",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-f",
        "bv*+ba/b",
        "-S",
        "res,proto:https,ext:mp4:m4a",
        "--merge-output-format",
        "mp4",
        "--remux-video",
        "mp4",
        "--print",
        "before_dl:__MC_TW_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_TW_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(stage_template);
    args.push("--".to_string());
    args.push(target_url);

    let staged = run_direct_conversion(
        app,
        job_state,
        &staging_dir,
        args,
        EVENT_CHANNEL,
        MARKER_TITLE,
        MARKER_FINAL_PATH,
        "Downloading Twitter / X clip for GIF...",
        humanize_twitter_error,
    )
    .await?;

    let input_mp4 = PathBuf::from(&staged.output_path);
    if !input_mp4.is_file() {
        return Err("Downloaded source video could not be found for GIF conversion.".into());
    }

    let stem = input_mp4
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("twitter_gif");
    let final_gif = unique_output_path(&out_dir, stem, "gif");

    let (_guard, cancel_token) = job_state.begin_job()?;
    let _ = app.emit(
        EVENT_CHANNEL,
        ConversionProgressEvent {
            stage: "converting".into(),
            percent: None,
            speed: None,
            eta: None,
            status_line: "Encoding animated GIF (palettegen)...".into(),
        },
    );

    let vf = "fps=15,scale=480:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3";
    let mut cmd = build_command("ffmpeg");
    cmd.args(["-hide_banner", "-nostdin", "-n", "-loglevel", "error", "-i"])
        .arg(&input_mp4)
        .args(["-vf", vf, "-loop", "0"])
        .arg(&final_gif)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Failed to start ffmpeg for GIF encoding: {err}. Verify ffmpeg is on PATH."))?;
    job_state.set_pid(child.id());

    let stderr = child.stderr.take();
    let (tx, mut rx) = mpsc::channel::<String>(64);
    if let Some(err) = stderr {
        tokio::spawn(async move {
            let mut reader = BufReader::new(err);
            let mut buf = Vec::new();
            while let Ok(n) = reader.read_until(b'\n', &mut buf).await {
                if n == 0 {
                    break;
                }
                let line = decode_output_bytes(&buf);
                buf.clear();
                if tx.send(line).await.is_err() {
                    break;
                }
            }
        });
    }

    let mut stderr_lines = Vec::new();
    while let Some(line) = rx.recv().await {
        let trimmed = line.trim();
        if !trimmed.is_empty() && stderr_lines.len() < 12 {
            stderr_lines.push(trimmed.to_string());
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed waiting for ffmpeg GIF encoder: {err}"))?;
    job_state.set_pid(None);

    if cancel_token.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&final_gif);
        return Err("Conversion cancelled.".into());
    }

    if !status.success() {
        let _ = fs::remove_file(&final_gif);
        let detail = stderr_lines.join(" ").trim().to_string();
        return Err(if detail.is_empty() {
            "ffmpeg failed to encode animated GIF.".into()
        } else {
            format!("ffmpeg GIF error: {detail}")
        });
    }

    Ok(ConvertResult {
        output_path: final_gif.to_string_lossy().into_owned(),
        output_dir: out_dir.to_string_lossy().into_owned(),
        title: staged.title,
        already_existed: false,
    })
}

/// Translates common Twitter / X `yt-dlp` errors into clear, readable messages.
pub fn humanize_twitter_error(stderr: &str, fallback: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("no video could be found") || lower.contains("no video formats") {
        return "This Twitter / X post does not contain a downloadable video or GIF.".into();
    }
    if lower.contains("nsfw") || lower.contains("age-restricted") || lower.contains("sensitive") {
        return "This Twitter / X post is age-restricted or marked sensitive and requires login.".into();
    }
    if lower.contains("protected") || lower.contains("private") || lower.contains("not authorized") {
        return "This Twitter / X post is from a protected/private account.".into();
    }
    if lower.contains("could not authenticate") || lower.contains("log in") || lower.contains("login") {
        return "Twitter / X required authentication for this post. Try a public post or update yt-dlp (yt-dlp -U).".into();
    }
    if lower.contains("http error 429") || lower.contains("rate limit") {
        return "Twitter / X rate-limited this request (HTTP 429). Wait a moment before retrying.".into();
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
    fn validates_supported_twitter_urls() {
        assert_eq!(
            validate_twitter_url("https://x.com/example/status/1841234567890123456").unwrap(),
            "https://x.com/example/status/1841234567890123456"
        );
        assert_eq!(
            validate_twitter_url("https://twitter.com/jack/status/20?s=46").unwrap(),
            "https://x.com/jack/status/20"
        );
        assert_eq!(
            validate_twitter_url("https://mobile.twitter.com/i/web/status/1234567890").unwrap(),
            "https://x.com/i/status/1234567890"
        );
        assert_eq!(
            validate_twitter_url("https://vxtwitter.com/user/status/999888777").unwrap(),
            "https://x.com/user/status/999888777"
        );
    }

    #[test]
    fn rejects_invalid_twitter_urls() {
        assert!(validate_twitter_url("").is_err());
        assert!(validate_twitter_url("--exec whoami").is_err());
        assert!(validate_twitter_url("https://x.com/example").is_err());
        assert!(validate_twitter_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_err());
    }

    #[test]
    fn humanizes_twitter_no_video_error() {
        let msg = humanize_twitter_error("ERROR: [twitter] 123: No video could be found in this tweet", "fallback");
        assert!(msg.contains("does not contain a downloadable video or GIF"));
    }
}
