use crate::models::{
    ConversionProgressEvent, ConvertResult, DependencyStatus, ParsedYouTubeUrl,
    PlaylistConvertRequest, PlaylistItemRecord, PlaylistItemStatus, PlaylistPreview,
    PlaylistProgressEvent, PlaylistSummary, ResolutionOption, ToolCheck, UrlKind, VideoInfo,
};
use crate::paths::{ensure_dir, platform_format_dir, playlist_output_dir, playlist_output_path};
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;
use url::Url;

pub const PLATFORM_KEY: &str = "youtube";

/// Zero-sized handle implementing the shared `PlatformConverter` trait for YouTube.
#[allow(dead_code)]
pub struct YouTubePlatform;

impl crate::platforms::PlatformConverter for YouTubePlatform {
    fn platform_key(&self) -> &'static str {
        PLATFORM_KEY
    }

    fn validate_url(&self, raw_url: &str) -> Result<String, String> {
        parse_and_validate_url(raw_url).map(|parsed| parsed.normalized_url)
    }
}
const MP3_BITRATE: &str = "192K";
const STANDARD_HEIGHTS: [u32; 6] = [144, 240, 360, 480, 720, 1080];
const ALLOWED_HOSTS: [&str; 6] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
    "www.youtu.be",
];

// Sentinel prefixes used with `yt-dlp --print` for reliable, unambiguous line parsing.
const MARKER_TITLE: &str = "__MC_TITLE__:";
const MARKER_FINAL_PATH: &str = "__MC_FINAL_PATH__:";
const MARKER_PL_START: &str = "__MC_PL_START__:";
const MARKER_PL_DONE: &str = "__MC_PL_DONE__:";

/// Checks whether `yt-dlp` and `ffmpeg` are reachable on `PATH`.
pub async fn check_dependencies() -> DependencyStatus {
    let (yt_dlp, ffmpeg) = tokio::join!(
        check_tool("yt-dlp", "--version"),
        check_tool("ffmpeg", "-version")
    );
    let all_ready = yt_dlp.installed && ffmpeg.installed;
    DependencyStatus {
        yt_dlp,
        ffmpeg,
        all_ready,
    }
}

async fn check_tool(binary: &str, version_flag: &str) -> ToolCheck {
    let mut cmd = build_command(binary);
    cmd.arg(version_flag)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    match cmd.output().await {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let version = stdout
                .lines()
                .next()
                .map(|line| line.trim().to_string())
                .filter(|s| !s.is_empty());
            ToolCheck {
                installed: true,
                version,
                error: None,
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            ToolCheck {
                installed: false,
                version: None,
                error: Some(format!(
                    "{binary} returned exit code {:?}: {}",
                    output.status.code(),
                    stderr.trim()
                )),
            }
        }
        Err(err) => ToolCheck {
            installed: false,
            version: None,
            error: Some(format!(
                "{binary} was not found on PATH ({err}). Install it and restart the app."
            )),
        },
    }
}

/// Strictly validates a YouTube URL (watch, youtu.be, shorts, playlist, or watch+list)
/// and rejects non-YouTube domains or suspicious flag-like inputs.
pub fn parse_and_validate_url(raw: &str) -> Result<ParsedYouTubeUrl, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a YouTube video, Short, or playlist URL.".into());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid URL: URL cannot begin with a hyphen.".into());
    }

    let parsed = Url::parse(trimmed)
        .map_err(|_| "Invalid URL format. Paste a full https://youtube.com/... or https://youtu.be/... link.".to_string())?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http:// and https:// YouTube URLs are supported.".into());
    }

    let host = parsed
        .host_str()
        .map(|h| h.to_ascii_lowercase())
        .unwrap_or_default();

    if !ALLOWED_HOSTS.contains(&host.as_str()) {
        return Err("That domain is not supported yet. Enter a youtube.com or youtu.be link.".into());
    }

    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|iter| iter.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();

    let query_map: HashMap<String, String> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    let playlist_id = query_map
        .get("list")
        .filter(|id| is_valid_youtube_id(id))
        .cloned();

    let video_id = if host == "youtu.be" || host == "www.youtu.be" {
        segments.first().filter(|id| is_valid_youtube_id(id)).map(|s| s.to_string())
    } else if segments.first().copied() == Some("shorts") {
        segments.get(1).filter(|id| is_valid_youtube_id(id)).map(|s| s.to_string())
    } else if segments.first().copied() == Some("watch") || segments.is_empty() {
        query_map
            .get("v")
            .filter(|id| is_valid_youtube_id(id))
            .cloned()
    } else {
        None
    };

    match (video_id, playlist_id) {
        (Some(vid), Some(lid)) => Ok(ParsedYouTubeUrl {
            kind: UrlKind::VideoInPlaylist,
            normalized_url: format!("https://www.youtube.com/watch?v={vid}&list={lid}"),
            video_id: Some(vid),
            playlist_id: Some(lid),
        }),
        (None, Some(lid)) => Ok(ParsedYouTubeUrl {
            kind: UrlKind::Playlist,
            normalized_url: format!("https://www.youtube.com/playlist?list={lid}"),
            video_id: None,
            playlist_id: Some(lid),
        }),
        (Some(vid), None) => Ok(ParsedYouTubeUrl {
            kind: UrlKind::SingleVideo,
            normalized_url: if segments.first().copied() == Some("shorts") {
                format!("https://www.youtube.com/shorts/{vid}")
            } else {
                format!("https://www.youtube.com/watch?v={vid}")
            },
            video_id: Some(vid),
            playlist_id: None,
        }),
        (None, None) => Err(
            "Could not find a video or playlist ID in that YouTube URL. Supported links include watch?v=..., youtu.be/..., shorts/..., and playlist?list=..."
                .into(),
        ),
    }
}

fn is_valid_youtube_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn single_video_canonical_url(parsed: &ParsedYouTubeUrl) -> Result<String, String> {
    match &parsed.video_id {
        Some(vid) => {
            if parsed.normalized_url.contains("/shorts/") {
                Ok(format!("https://www.youtube.com/shorts/{vid}"))
            } else {
                Ok(format!("https://www.youtube.com/watch?v={vid}"))
            }
        }
        None => Err("This URL is a playlist link. Switch to playlist mode to download it.".into()),
    }
}

fn playlist_canonical_url(parsed: &ParsedYouTubeUrl) -> Result<(String, String), String> {
    match &parsed.playlist_id {
        Some(lid) => Ok((
            lid.clone(),
            format!("https://www.youtube.com/playlist?list={lid}"),
        )),
        None => Err("This URL does not contain a YouTube playlist ID (list=...).".into()),
    }
}

/// Fetches metadata and available 144p-1080p video resolutions for a single YouTube video or Short.
pub async fn get_video_info(raw_url: &str) -> Result<VideoInfo, String> {
    let parsed = parse_and_validate_url(raw_url)?;
    let target_url = single_video_canonical_url(&parsed)?;

    let mut cmd = build_command("yt-dlp");
    cmd.args(["--no-playlist", "--no-warnings", "-J", "--"])
        .arg(&target_url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|err| format!("Failed to run yt-dlp: {err}. Ensure yt-dlp is installed on PATH."))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(humanize_yt_dlp_error(&stderr, "Could not fetch video details."));
    }

    let json: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| format!("Failed to parse video metadata from yt-dlp: {err}"))?;

    let title = json
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("Untitled video")
        .to_string();
    let video_id = json
        .get("id")
        .and_then(Value::as_str)
        .or(parsed.video_id.as_deref())
        .unwrap_or("unknown")
        .to_string();
    let uploader = json
        .get("uploader")
        .or_else(|| json.get("channel"))
        .and_then(Value::as_str)
        .map(String::from);
    let duration_seconds = json
        .get("duration")
        .and_then(Value::as_f64)
        .map(|d| d.max(0.0).round() as u64);
    let thumbnail = json
        .get("thumbnail")
        .and_then(Value::as_str)
        .map(String::from);

    let (is_vertical, resolutions, default_height) = extract_resolutions(&json);

    Ok(VideoInfo {
        title,
        video_id,
        uploader,
        duration_seconds,
        thumbnail,
        is_vertical,
        resolutions,
        default_height,
    })
}

/// Maps yt-dlp format entries onto the fixed `144p`–`1080p` rungs (never offering above 1080p).
/// For vertical Shorts (`height > width`), uses `min(width, height)` so 1080x1920 maps to 1080p.
fn extract_resolutions(json: &Value) -> (bool, Vec<ResolutionOption>, u32) {
    let mut is_vertical = false;
    let mut observed: HashSet<u32> = HashSet::new();

    if let Some(formats) = json.get("formats").and_then(Value::as_array) {
        for fmt in formats {
            let vcodec = fmt.get("vcodec").and_then(Value::as_str).unwrap_or("none");
            if vcodec == "none" {
                continue;
            }
            let width = fmt.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
            let height = fmt.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
            if height == 0 {
                continue;
            }

            let effective = if width > 0 && height > width {
                is_vertical = true;
                width.min(height)
            } else {
                height
            };

            if effective <= 1080 {
                // Match exact rung or snap slightly non-standard dimensions (e.g. 1072 -> 1080).
                if let Some(rung) = match_standard_rung(effective) {
                    observed.insert(rung);
                }
            } else {
                // Higher than 1080p means a 1080p fallback cap is still achievable.
                observed.insert(1080);
            }
        }
    }

    // If yt-dlp returned unusual dimensions and none matched, enable the closest safe fallback rung.
    if observed.is_empty() {
        observed.insert(360);
    }

    let resolutions: Vec<ResolutionOption> = STANDARD_HEIGHTS
        .iter()
        .map(|&h| ResolutionOption {
            height: h,
            label: format!("{h}p"),
            available: observed.contains(&h),
        })
        .collect();

    let default_height = resolutions
        .iter()
        .rev()
        .find(|r| r.available)
        .map(|r| r.height)
        .unwrap_or(720);

    (is_vertical, resolutions, default_height)
}

fn match_standard_rung(effective: u32) -> Option<u32> {
    STANDARD_HEIGHTS
        .iter()
        .copied()
        .find(|&rung| (effective as i32 - rung as i32).abs() <= 24)
        .or_else(|| STANDARD_HEIGHTS.iter().copied().rev().find(|&rung| rung <= effective))
}

/// Fetches a lightweight playlist preview (title, ID, item count, computed output path).
pub async fn get_playlist_preview(
    base_dir: &Path,
    raw_url: &str,
    format: &str,
) -> Result<PlaylistPreview, String> {
    let parsed = parse_and_validate_url(raw_url)?;
    let (playlist_id, playlist_url) = playlist_canonical_url(&parsed)?;
    let normalized_format = normalize_format(format)?;

    let (title, entries) = fetch_flat_playlist_metadata(&playlist_url).await?;
    let total_items = entries.len();
    let output_dir =
        playlist_output_path(base_dir, PLATFORM_KEY, normalized_format, &title, &playlist_id)
            .to_string_lossy()
            .into_owned();

    Ok(PlaylistPreview {
        playlist_id,
        title,
        total_items,
        output_dir,
    })
}

/// Downloads a single YouTube video or Short and extracts audio to 192 kbps MP3.
pub async fn convert_to_mp3(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
) -> Result<ConvertResult, String> {
    let parsed = parse_and_validate_url(raw_url)?;
    let target_url = single_video_canonical_url(&parsed)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp3"))?;
    let output_template = out_dir
        .join("%(title).100s [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--no-playlist",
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
        "before_dl:__MC_TITLE__:%(title)s",
        "--print",
        "after_move:__MC_FINAL_PATH__:%(filepath)s",
        "-o",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_single_conversion(app, job_state, &out_dir, args, "Converting to MP3 (192k)").await
}

/// Downloads a single YouTube video or Short capped at `max_height` (144..=1080) and merges to MP4.
pub async fn convert_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    raw_url: &str,
    max_height: u32,
    is_vertical: bool,
) -> Result<ConvertResult, String> {
    let parsed = parse_and_validate_url(raw_url)?;
    let target_url = single_video_canonical_url(&parsed)?;
    let capped_height = clamp_height(max_height);
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp4"))?;
    let output_template = out_dir
        .join("%(title).100s [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let format_selector = if is_vertical {
        format!("bv*[width<={capped_height}]+ba/b[width<={capped_height}]/b")
    } else {
        format!("bv*[height<={capped_height}]+ba/b[height<={capped_height}]/b")
    };

    let mut args: Vec<String> = vec![
        "--no-playlist",
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--windows-filenames",
        "--no-mtime",
        "--no-overwrites",
        "-f",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(format_selector);
    args.extend(
        [
            "--merge-output-format",
            "mp4",
            "--print",
            "before_dl:__MC_TITLE__:%(title)s",
            "--print",
            "after_move:__MC_FINAL_PATH__:%(filepath)s",
            "-o",
        ]
        .into_iter()
        .map(String::from),
    );
    args.push(output_template);
    args.push("--".to_string());
    args.push(target_url);

    run_single_conversion(
        app,
        job_state,
        &out_dir,
        args,
        &format!("Downloading MP4 ({capped_height}p max)"),
    )
    .await
}

async fn run_single_conversion(
    app: &AppHandle,
    job_state: &ActiveJobState,
    out_dir: &PathBuf,
    args: Vec<String>,
    initial_stage: &str,
) -> Result<ConvertResult, String> {
    let (_guard, cancel_token) = job_state.begin_job()?;

    emit_single_progress(
        app,
        ConversionProgressEvent {
            stage: "starting".into(),
            percent: Some(0.0),
            speed: None,
            eta: None,
            status_line: initial_stage.into(),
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

        if let Some(existing) = parse_already_downloaded_path(trimmed) {
            already_existed = true;
            if final_path.is_none() {
                final_path = Some(existing);
            }
            emit_single_progress(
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
            emit_single_progress(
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

        if let Some(merged) = parse_merger_destination(trimmed) {
            final_path = Some(merged);
            emit_single_progress(
                app,
                ConversionProgressEvent {
                    stage: "merging".into(),
                    percent: Some(98.0),
                    speed: None,
                    eta: None,
                    status_line: "Merging video and audio into MP4...".into(),
                },
            );
            continue;
        }

        if let Some(progress) = parse_download_progress(trimmed) {
            if last_emit.elapsed() >= Duration::from_millis(120) || progress.percent == Some(100.0) {
                emit_single_progress(app, progress);
                last_emit = Instant::now();
            }
            continue;
        }

        if trimmed.starts_with("[download] Destination:") {
            emit_single_progress(
                app,
                ConversionProgressEvent {
                    stage: "downloading".into(),
                    percent: Some(0.0),
                    speed: None,
                    eta: None,
                    status_line: "Starting stream download...".into(),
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
        return Err(humanize_yt_dlp_error(&combined, "Conversion failed."));
    }

    let resolved_output = final_path.unwrap_or_else(|| out_dir.to_string_lossy().into_owned());
    Ok(ConvertResult {
        output_path: resolved_output,
        output_dir: out_dir.to_string_lossy().into_owned(),
        title,
        already_existed,
    })
}

/// Converts an entire YouTube playlist with archive resume, ignore-errors, polite delays,
/// live progress events, and a structured end-of-run summary.
pub async fn convert_playlist(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    request: PlaylistConvertRequest,
) -> Result<PlaylistSummary, String> {
    let parsed = parse_and_validate_url(&request.url)?;
    let (playlist_id, playlist_url) = playlist_canonical_url(&parsed)?;
    let normalized_format = normalize_format(&request.format)?;
    let capped_height = clamp_height(request.max_height.unwrap_or(1080));

    let min_sleep = request.min_sleep_seconds.unwrap_or(0).min(120);
    let max_sleep = request.max_sleep_seconds.unwrap_or(min_sleep).max(min_sleep).min(180);

    let (_guard, cancel_token) = job_state.begin_job()?;

    emit_playlist_progress(
        app,
        PlaylistProgressEvent {
            current_index: 0,
            total_items: 0,
            video_id: None,
            title: "Reading playlist metadata...".into(),
            status: PlaylistItemStatus::Downloading,
            percent: Some(0.0),
            message: "Fetching item list from YouTube".into(),
        },
    );

    let (playlist_title, title_map) = fetch_flat_playlist_metadata(&playlist_url).await?;
    if cancel_token.load(Ordering::SeqCst) {
        let fallback_dir = playlist_output_path(
            base_dir,
            PLATFORM_KEY,
            normalized_format,
            &playlist_title,
            &playlist_id,
        );
        let archive_path = fallback_dir.join("archive.txt");
        return Ok(PlaylistSummary {
            playlist_title,
            playlist_id,
            output_dir: fallback_dir.to_string_lossy().into_owned(),
            archive_path: archive_path.to_string_lossy().into_owned(),
            total_items: title_map.len(),
            succeeded: Vec::new(),
            skipped: Vec::new(),
            failed: Vec::new(),
            cancelled: true,
            exit_error: None,
        });
    }

    let mut total_items = title_map.len();
    let out_dir = playlist_output_dir(
        base_dir,
        PLATFORM_KEY,
        normalized_format,
        &playlist_title,
        &playlist_id,
    )?;
    let archive_path = out_dir.join("archive.txt");
    let output_template = out_dir
        .join("%(playlist_index)03d - %(title).75s [%(id)s].%(ext)s")
        .to_string_lossy()
        .into_owned();

    let mut args: Vec<String> = vec![
        "--yes-playlist",
        "--newline",
        "--no-quiet",
        "--no-simulate",
        "--progress",
        "--ignore-errors",
        "--no-abort-on-error",
        "--retries",
        "3",
        "--fragment-retries",
        "3",
        "--windows-filenames",
        "--no-mtime",
        "--download-archive",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    args.push(archive_path.to_string_lossy().into_owned());

    if request.restrict_filenames.unwrap_or(false) {
        args.push("--restrict-filenames".to_string());
    }

    if min_sleep > 0 {
        args.push("--sleep-interval".to_string());
        args.push(min_sleep.to_string());
        if max_sleep > min_sleep {
            args.push("--max-sleep-interval".to_string());
            args.push(max_sleep.to_string());
        }
    }

    if normalized_format == "mp3" {
        args.extend(
            ["-x", "--audio-format", "mp3", "--audio-quality", MP3_BITRATE]
                .into_iter()
                .map(String::from),
        );
    } else {
        let selector = format!("bv*[height<={capped_height}]+ba/b[height<={capped_height}]/b");
        args.push("-f".to_string());
        args.push(selector);
        args.push("--merge-output-format".to_string());
        args.push("mp4".to_string());
    }

    args.extend(
        [
            "--print",
            "before_dl:__MC_PL_START__:%(playlist_index)s\t%(n_entries)s\t%(id)s\t%(title)s",
            "--print",
            "after_move:__MC_PL_DONE__:%(playlist_index)s\t%(id)s\t%(title)s\t%(filepath)s",
            "-o",
        ]
        .into_iter()
        .map(String::from),
    );
    args.push(output_template);
    args.push("--".to_string());
    args.push(playlist_url);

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
    let (tx, mut rx) = mpsc::channel::<(bool, String)>(512);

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

    let mut current_index: usize = 0;
    let mut current_video_id: Option<String> = None;
    let mut current_title = String::new();
    let mut last_download_emit = Instant::now() - Duration::from_secs(1);

    let mut succeeded: Vec<PlaylistItemRecord> = Vec::new();
    let mut skipped: Vec<PlaylistItemRecord> = Vec::new();
    let mut failed: Vec<PlaylistItemRecord> = Vec::new();
    let mut seen_succeeded: HashSet<String> = HashSet::new();
    let mut seen_skipped: HashSet<String> = HashSet::new();
    let mut seen_failed: HashSet<String> = HashSet::new();
    let mut fatal_errors: Vec<String> = Vec::new();

    while let Some((is_stderr, line)) = rx.recv().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(payload) = trimmed.strip_prefix(MARKER_PL_START) {
            let mut parts = payload.splitn(4, '\t');
            if let Some(idx_s) = parts.next() {
                if let Ok(idx) = idx_s.trim().parse::<usize>() {
                    current_index = idx;
                }
            }
            if let Some(total_s) = parts.next() {
                if let Ok(tot) = total_s.trim().parse::<usize>() {
                    if tot > total_items {
                        total_items = tot;
                    }
                }
            }
            let vid = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let title = parts.next().map(|s| s.trim().to_string()).unwrap_or_default();

            current_video_id = vid.clone();
            current_title = if !title.is_empty() {
                title
            } else {
                lookup_title(&title_map, vid.as_deref())
            };

            emit_playlist_progress(
                app,
                PlaylistProgressEvent {
                    current_index,
                    total_items,
                    video_id: vid,
                    title: current_title.clone(),
                    status: PlaylistItemStatus::Downloading,
                    percent: Some(0.0),
                    message: "Starting item download".into(),
                },
            );
            last_download_emit = Instant::now();
            continue;
        }

        if let Some(payload) = trimmed.strip_prefix(MARKER_PL_DONE) {
            let mut parts = payload.splitn(4, '\t');
            let idx = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
            if let Some(i) = idx {
                current_index = i;
            }
            let vid = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            let title = parts
                .next()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| lookup_title(&title_map, vid.as_deref()));
            let out_path = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

            let key = vid.clone().unwrap_or_else(|| format!("idx:{current_index}:{title}"));
            if seen_succeeded.insert(key) {
                succeeded.push(PlaylistItemRecord {
                    index: Some(current_index),
                    video_id: vid.clone(),
                    title: title.clone(),
                    url: vid.as_deref().map(watch_url),
                    output_path: out_path,
                    reason: None,
                });
            }

            emit_playlist_progress(
                app,
                PlaylistProgressEvent {
                    current_index,
                    total_items,
                    video_id: vid,
                    title,
                    status: PlaylistItemStatus::Downloaded,
                    percent: Some(100.0),
                    message: "Saved".into(),
                },
            );
            continue;
        }

        if is_stderr {
            if let Some((vid, reason)) = parse_playlist_error_line(trimmed) {
                let key = vid.clone();
                let title = lookup_title(&title_map, Some(&vid));
                if seen_failed.insert(key) {
                    failed.push(PlaylistItemRecord {
                        index: if current_index > 0 { Some(current_index) } else { None },
                        video_id: Some(vid.clone()),
                        title: title.clone(),
                        url: Some(watch_url(&vid)),
                        output_path: None,
                        reason: Some(reason.clone()),
                    });
                }
                emit_playlist_progress(
                    app,
                    PlaylistProgressEvent {
                        current_index,
                        total_items,
                        video_id: Some(vid),
                        title,
                        status: PlaylistItemStatus::Failed,
                        percent: None,
                        message: reason,
                    },
                );
            } else if trimmed.starts_with("ERROR:") {
                if fatal_errors.len() < 10 {
                    let context = if current_index > 0 {
                        let id_part = current_video_id
                            .as_deref()
                            .map(|id| format!(" [{id}]"))
                            .unwrap_or_default();
                        let title_part = if current_title.is_empty() {
                            String::new()
                        } else {
                            format!(" \"{}\"", current_title)
                        };
                        format!("Item #{current_index}{title_part}{id_part} — {trimmed}")
                    } else {
                        trimmed.to_string()
                    };
                    fatal_errors.push(context);
                }
            }
            continue;
        }

        // Parse "[download] Downloading item 42 of 432"
        if let Some((idx, tot)) = parse_playlist_item_counter(trimmed) {
            current_index = idx;
            if tot > total_items {
                total_items = tot;
            }
            continue;
        }

        // Parse archived items: "[download] dQw4w9WgXcQ: has already been recorded in the archive"
        if let Some(vid) = parse_archive_skip_id(trimmed) {
            let title = lookup_title(&title_map, Some(&vid));
            if seen_skipped.insert(vid.clone()) {
                skipped.push(PlaylistItemRecord {
                    index: if current_index > 0 { Some(current_index) } else { None },
                    video_id: Some(vid.clone()),
                    title: title.clone(),
                    url: Some(watch_url(&vid)),
                    output_path: None,
                    reason: Some("Already recorded in archive.txt".into()),
                });
            }
            emit_playlist_progress(
                app,
                PlaylistProgressEvent {
                    current_index: current_index.max(succeeded.len() + skipped.len() + failed.len()),
                    total_items,
                    video_id: Some(vid),
                    title,
                    status: PlaylistItemStatus::Skipped,
                    percent: Some(100.0),
                    message: "Skipped (already archived)".into(),
                },
            );
            continue;
        }

        // Parse already-on-disk skips
        if let Some(path) = parse_already_downloaded_path(trimmed) {
            let key = current_video_id.clone().unwrap_or_else(|| path.clone());
            let title = if !current_title.is_empty() {
                current_title.clone()
            } else {
                lookup_title(&title_map, current_video_id.as_deref())
            };
            if seen_skipped.insert(key) {
                skipped.push(PlaylistItemRecord {
                    index: if current_index > 0 { Some(current_index) } else { None },
                    video_id: current_video_id.clone(),
                    title: title.clone(),
                    url: current_video_id.as_deref().map(watch_url),
                    output_path: Some(path),
                    reason: Some("File already exists".into()),
                });
            }
            emit_playlist_progress(
                app,
                PlaylistProgressEvent {
                    current_index,
                    total_items,
                    video_id: current_video_id.clone(),
                    title,
                    status: PlaylistItemStatus::Skipped,
                    percent: Some(100.0),
                    message: "Skipped (file already exists)".into(),
                },
            );
            continue;
        }

        // Throttle per-percent progress events so large 400+ item playlists never flood IPC.
        if let Some(progress) = parse_download_progress(trimmed) {
            if last_download_emit.elapsed() >= Duration::from_millis(200) || progress.percent == Some(100.0) {
                emit_playlist_progress(
                    app,
                    PlaylistProgressEvent {
                        current_index,
                        total_items,
                        video_id: current_video_id.clone(),
                        title: if current_title.is_empty() {
                            "Downloading item...".into()
                        } else {
                            current_title.clone()
                        },
                        status: PlaylistItemStatus::Downloading,
                        percent: progress.percent,
                        message: progress.status_line,
                    },
                );
                last_download_emit = Instant::now();
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed while waiting for yt-dlp to exit: {err}"))?;
    job_state.set_pid(None);

    let cancelled = cancel_token.load(Ordering::SeqCst);
    let processed_count = succeeded.len() + skipped.len() + failed.len();

    // With --ignore-errors, yt-dlp returns exit code 1 when any playlist item fails.
    // Only escalate to an error if nothing was processed and the user did not cancel.
    if !cancelled && !status.success() && processed_count == 0 && !fatal_errors.is_empty() {
        return Err(humanize_yt_dlp_error(
            &fatal_errors.join("\n"),
            "Playlist download failed.",
        ));
    }

    let exit_error = if !cancelled && !fatal_errors.is_empty() {
        Some(humanize_yt_dlp_error(
            &fatal_errors.join("\n"),
            "yt-dlp stopped before finishing the playlist.",
        ))
    } else if !cancelled && !status.success() && processed_count < total_items {
        Some(format!(
            "yt-dlp exited early (code {:?}) after processing {processed_count} of {total_items} items.",
            status.code()
        ))
    } else {
        None
    };

    Ok(PlaylistSummary {
        playlist_title,
        playlist_id,
        output_dir: out_dir.to_string_lossy().into_owned(),
        archive_path: archive_path.to_string_lossy().into_owned(),
        total_items: total_items.max(processed_count),
        succeeded,
        skipped,
        failed,
        cancelled,
        exit_error,
    })
}

async fn fetch_flat_playlist_metadata(
    playlist_url: &str,
) -> Result<(String, HashMap<String, String>), String> {
    let mut cmd = build_command("yt-dlp");
    cmd.args([
        "--flat-playlist",
        "--dump-single-json",
        "--no-warnings",
        "--",
    ])
    .arg(playlist_url)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|err| format!("Failed to run yt-dlp: {err}. Verify yt-dlp is on PATH."))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(humanize_yt_dlp_error(
            &stderr,
            "Could not load playlist metadata.",
        ));
    }

    let json: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| format!("Failed to parse playlist metadata: {err}"))?;

    let title = json
        .get("title")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "YouTube Playlist".into());

    let mut titles = HashMap::new();
    if let Some(entries) = json.get("entries").and_then(Value::as_array) {
        for (idx, entry) in entries.iter().enumerate() {
            let id = entry
                .get("id")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| format!("entry-{idx}"));
            let entry_title = entry
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled item")
                .to_string();
            titles.insert(id, entry_title);
        }
    }

    Ok((title, titles))
}

fn normalize_format(format: &str) -> Result<&'static str, String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "mp3" => Ok("mp3"),
        "mp4" => Ok("mp4"),
        other => Err(format!("Unsupported format '{other}'. Choose MP3 or MP4.")),
    }
}

fn clamp_height(height: u32) -> u32 {
    height.clamp(144, 1080)
}

fn watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

fn lookup_title(map: &HashMap<String, String>, video_id: Option<&str>) -> String {
    if let Some(id) = video_id {
        if let Some(t) = map.get(id) {
            return t.clone();
        }
        return format!("Video {id}");
    }
    "Untitled item".into()
}

fn emit_single_progress(app: &AppHandle, event: ConversionProgressEvent) {
    let _ = app.emit("conversion-progress", event);
}

fn emit_playlist_progress(app: &AppHandle, event: PlaylistProgressEvent) {
    let _ = app.emit("playlist-progress", event);
}

/// Parses `[download]  42.3% of  15.20MiB at  3.10MiB/s ETA 00:03`.
pub fn parse_download_progress(line: &str) -> Option<ConversionProgressEvent> {
    let rest = line.strip_prefix("[download]")?.trim();
    let pct_pos = rest.find('%')?;
    let pct_str = rest[..pct_pos].trim();
    let percent = pct_str.parse::<f64>().ok()?;

    let speed = rest.split(" at ").nth(1).map(|part| {
        part.split(" ETA ")
            .next()
            .unwrap_or(part)
            .trim()
            .to_string()
    });
    let eta = rest
        .split(" ETA ")
        .nth(1)
        .map(|part| part.split_whitespace().next().unwrap_or(part).trim().to_string());

    let mut summary = format!("{percent:.1}%");
    if let Some(ref s) = speed {
        if !s.is_empty() && s != "Unknown" {
            summary.push_str(&format!("  {s}"));
        }
    }
    if let Some(ref e) = eta {
        if !e.is_empty() && e != "Unknown" {
            summary.push_str(&format!("  ETA {e}"));
        }
    }

    Some(ConversionProgressEvent {
        stage: "downloading".into(),
        percent: Some(percent.clamp(0.0, 100.0)),
        speed,
        eta,
        status_line: summary,
    })
}

/// Parses `[download] Downloading item 42 of 432`.
pub fn parse_playlist_item_counter(line: &str) -> Option<(usize, usize)> {
    let rest = line.strip_prefix("[download] Downloading item ")?;
    let mut parts = rest.split(" of ");
    let current = parts.next()?.trim().parse::<usize>().ok()?;
    let total = parts
        .next()?
        .split_whitespace()
        .next()?
        .trim()
        .parse::<usize>()
        .ok()?;
    Some((current, total))
}

/// Parses `[download] <video_id>: has already been recorded in the archive`.
pub fn parse_archive_skip_id(line: &str) -> Option<String> {
    if !line.contains("has already been recorded in the archive") {
        return None;
    }
    let rest = line.strip_prefix("[download]")?.trim();
    let id = rest.split(':').next()?.trim();
    if is_valid_youtube_id(id) {
        Some(id.to_string())
    } else {
        None
    }
}

/// Parses `[download] D:\...\file.mp3 has already been downloaded`.
pub fn parse_already_downloaded_path(line: &str) -> Option<String> {
    let rest = line.strip_prefix("[download]")?.trim();
    let path = rest.strip_suffix("has already been downloaded")?.trim();
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

/// Parses `[Merger] Merging formats into "D:\...\file.mp4"`.
pub fn parse_merger_destination(line: &str) -> Option<String> {
    let rest = line.strip_prefix("[Merger] Merging formats into ")?;
    Some(rest.trim().trim_matches('"').to_string())
}

/// Parses `ERROR: [youtube] dQw4w9WgXcQ: Video unavailable`.
pub fn parse_playlist_error_line(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("ERROR:")?.trim();
    let after_tag = if let Some(stripped) = rest.strip_prefix("[youtube]") {
        stripped.trim()
    } else if let Some(stripped) = rest.strip_prefix("[youtube:tab]") {
        stripped.trim()
    } else {
        return None;
    };

    let (id, msg) = after_tag.split_once(':')?;
    let clean_id = id.trim();
    if !is_valid_youtube_id(clean_id) {
        return None;
    }
    Some((clean_id.to_string(), msg.trim().to_string()))
}

fn humanize_yt_dlp_error(stderr: &str, fallback: &str) -> String {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("private video") {
        return "This video is private and cannot be accessed.".into();
    }
    if lower.contains("video unavailable") || lower.contains("has been removed") {
        return "This video is unavailable or has been removed.".into();
    }
    if lower.contains("sign in to confirm") || lower.contains("age-restricted") {
        return "YouTube requires sign-in or age confirmation for this video.".into();
    }
    if lower.contains("playlist does not exist") || lower.contains("incomplete youtube id") {
        return "That playlist does not exist or its ID is incomplete.".into();
    }
    if lower.contains("http error 429") || lower.contains("too many requests") {
        return "YouTube rate-limited requests (HTTP 429). Wait a moment or raise the sleep interval.".into();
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
    fn validates_supported_youtube_urls() {
        let watch = parse_and_validate_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(watch.kind, UrlKind::SingleVideo);
        assert_eq!(watch.video_id.as_deref(), Some("dQw4w9WgXcQ"));

        let short = parse_and_validate_url("https://youtu.be/abc123_XYZ-").unwrap();
        assert_eq!(short.kind, UrlKind::SingleVideo);
        assert_eq!(short.video_id.as_deref(), Some("abc123_XYZ-"));

        let shorts = parse_and_validate_url("https://youtube.com/shorts/9bZkp7q19f0").unwrap();
        assert_eq!(shorts.kind, UrlKind::SingleVideo);
        assert_eq!(shorts.video_id.as_deref(), Some("9bZkp7q19f0"));

        let playlist = parse_and_validate_url(
            "https://www.youtube.com/playlist?list=PL1234567890abcdef",
        )
        .unwrap();
        assert_eq!(playlist.kind, UrlKind::Playlist);
        assert_eq!(playlist.playlist_id.as_deref(), Some("PL1234567890abcdef"));

        let combo = parse_and_validate_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1234567890abcdef",
        )
        .unwrap();
        assert_eq!(combo.kind, UrlKind::VideoInPlaylist);
        assert_eq!(combo.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(combo.playlist_id.as_deref(), Some("PL1234567890abcdef"));
    }

    #[test]
    fn rejects_invalid_or_unsafe_urls() {
        assert!(parse_and_validate_url("--exec whoami").is_err());
        assert!(parse_and_validate_url("https://evil.example/watch?v=abc").is_err());
        assert!(parse_and_validate_url("file:///C:/Windows/win.ini").is_err());
        assert!(parse_and_validate_url("https://youtube.com/watch?v=bad;rm").is_err());
    }

    #[test]
    fn parses_playlist_lines() {
        assert_eq!(
            parse_playlist_item_counter("[download] Downloading item 42 of 432"),
            Some((42, 432))
        );
        assert_eq!(
            parse_archive_skip_id("[download] dQw4w9WgXcQ: has already been recorded in the archive"),
            Some("dQw4w9WgXcQ".into())
        );
        assert_eq!(
            parse_playlist_error_line("ERROR: [youtube] AbC123_xyZ: Private video. Sign in if you've been granted access"),
            Some((
                "AbC123_xyZ".into(),
                "Private video. Sign in if you've been granted access".into()
            ))
        );
    }

    #[test]
    fn parses_download_progress_line() {
        let ev = parse_download_progress("[download]  42.3% of  15.20MiB at  3.10MiB/s ETA 00:03").unwrap();
        assert_eq!(ev.percent, Some(42.3));
        assert_eq!(ev.speed.as_deref(), Some("3.10MiB/s"));
        assert_eq!(ev.eta.as_deref(), Some("00:03"));
    }
}
