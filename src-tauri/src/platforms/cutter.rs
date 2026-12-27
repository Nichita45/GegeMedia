use crate::models::{
    ConversionProgressEvent, CutterVideoInfo, LocalConvertResult, VideoCutRequest, VideoGifRequest,
};
use crate::paths::{ensure_dir, platform_format_dir, unique_output_path};
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

pub const PLATFORM_KEY: &str = "cutter";
const EVENT_CHANNEL: &str = "cutter-progress";
const SUPPORTED_EXTS: [&str; 5] = ["mp4", "mkv", "mov", "webm", "avi"];

/// Inspects a local video file and probes its duration and dimensions via `ffprobe`.
pub async fn inspect_cutter_video(raw_path: &str) -> Result<CutterVideoInfo, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Choose a video file first.".into());
    }

    let path = PathBuf::from(trimmed);
    let metadata = fs::metadata(&path)
        .map_err(|err| format!("Could not read video file '{}': {err}", path.display()))?;
    if !metadata.is_file() {
        return Err("Please select a regular video file, not a folder.".into());
    }

    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if !SUPPORTED_EXTS.contains(&extension.as_str()) {
        return Err(format!(
            "Unsupported video type '.{extension}'. Choose MP4, MKV, MOV, WebM, or AVI."
        ));
    }

    let (duration_seconds, width, height) = probe_video_details(&path).await?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip")
        .to_string();

    Ok(CutterVideoInfo {
        path: path.to_string_lossy().into_owned(),
        file_name,
        stem,
        extension,
        size_bytes: metadata.len(),
        duration_seconds,
        width,
        height,
    })
}

async fn probe_video_details(path: &Path) -> Result<(f64, Option<u32>, Option<u32>), String> {
    let mut cmd = build_command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height:format=duration",
        "-of",
        "json",
    ])
    .arg(path)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let output = cmd
        .output()
        .await
        .map_err(|err| format!("Failed to run ffprobe: {err}. Verify ffmpeg/ffprobe is on PATH."))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Could not read video metadata: {}", stderr.trim()));
    }

    let json: Value = serde_json::from_slice(&output.stdout)
        .map_err(|err| format!("Failed to parse ffprobe output: {err}"))?;

    let duration = json
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let first_stream = json
        .get("streams")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first());

    let width = first_stream
        .and_then(|s| s.get("width"))
        .and_then(Value::as_u64)
        .map(|w| w as u32);
    let height = first_stream
        .and_then(|s| s.get("height"))
        .and_then(Value::as_u64)
        .map(|h| h as u32);

    Ok((duration.max(0.0), width, height))
}

/// Validates `0 <= start < end <= duration` and returns clip duration in seconds.
pub fn validate_trim_range(start: f64, end: f64, duration: f64) -> Result<f64, String> {
    if !start.is_finite() || !end.is_finite() {
        return Err("Start and end times must be valid numbers.".into());
    }
    if start < 0.0 {
        return Err("Start time cannot be negative.".into());
    }
    if end <= start {
        return Err("End time must be greater than start time.".into());
    }
    if duration > 0.0 && end > duration + 0.5 {
        return Err(format!(
            "End time ({end:.1}s) exceeds video duration ({duration:.1}s)."
        ));
    }
    Ok(end - start)
}

/// Formats seconds into compact filename-safe tag like `01m05s` or `1h02m03s`.
pub fn format_time_tag(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else {
        format!("{m:02}m{s:02}s")
    }
}

/// Exports a trimmed range as `.mp4` saved to `<base_dir>\cutter\mp4\`.
/// Uses `-c copy` when `fast_copy` is enabled, falling back cleanly to H.264/AAC re-encoding.
pub async fn cut_video_to_mp4(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    request: VideoCutRequest,
) -> Result<LocalConvertResult, String> {
    let info = inspect_cutter_video(&request.input_path).await?;
    let clip_duration = validate_trim_range(
        request.start_seconds,
        request.end_seconds,
        info.duration_seconds,
    )?;

    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "mp4"))?;
    let tag = format!(
        "{} [clip {}-{}]",
        info.stem,
        format_time_tag(request.start_seconds),
        format_time_tag(request.end_seconds)
    );
    let output_path = unique_output_path(&out_dir, &tag, "mp4");

    let (_guard, cancel_token) = job_state.begin_job()?;

    if request.fast_copy {
        let copy_args = vec![
            "-hide_banner".into(),
            "-nostdin".into(),
            "-n".into(),
            "-loglevel".into(),
            "error".into(),
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
            "-ss".into(),
            format!("{:.3}", request.start_seconds),
            "-to".into(),
            format!("{:.3}", request.end_seconds),
            "-i".into(),
            info.path.clone(),
            "-map".into(),
            "0:v?".into(),
            "-map".into(),
            "0:a?".into(),
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            output_path.to_string_lossy().into_owned(),
        ];

        match run_cutter_ffmpeg(
            app,
            job_state,
            &cancel_token,
            copy_args,
            clip_duration,
            "Fast-cutting MP4 (-c copy)...",
        )
        .await
        {
            Ok(()) => {
                return Ok(LocalConvertResult {
                    output_path: output_path.to_string_lossy().into_owned(),
                    output_dir: out_dir.to_string_lossy().into_owned(),
                    method: "Fast cut (no re-encoding)".into(),
                });
            }
            Err(_) if cancel_token.load(Ordering::SeqCst) => {
                let _ = fs::remove_file(&output_path);
                return Err("Export cancelled.".into());
            }
            Err(_) => {
                let _ = fs::remove_file(&output_path);
                emit_progress(
                    app,
                    ConversionProgressEvent {
                        stage: "converting".into(),
                        percent: Some(0.0),
                        speed: None,
                        eta: None,
                        status_line: "Fast copy incompatible — re-encoding H.264/AAC...".into(),
                    },
                );
            }
        }
    }

    let encode_args = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-n".into(),
        "-loglevel".into(),
        "error".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        "-ss".into(),
        format!("{:.3}", request.start_seconds),
        "-t".into(),
        format!("{:.3}", clip_duration),
        "-i".into(),
        info.path.clone(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "medium".into(),
        "-crf".into(),
        "20".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-movflags".into(),
        "+faststart".into(),
        output_path.to_string_lossy().into_owned(),
    ];

    if let Err(err) = run_cutter_ffmpeg(
        app,
        job_state,
        &cancel_token,
        encode_args,
        clip_duration,
        "Exporting frame-accurate MP4...",
    )
    .await
    {
        let _ = fs::remove_file(&output_path);
        return Err(err);
    }

    Ok(LocalConvertResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_dir: out_dir.to_string_lossy().into_owned(),
        method: if request.fast_copy {
            "Re-encoded MP4 (fallback after fast copy)".into()
        } else {
            "Frame-accurate H.264/AAC MP4".into()
        },
    })
}

/// Exports a trimmed video range as an animated `.gif` using ffmpeg's two-pass palette workflow.
/// Saves to `<base_dir>\cutter\gif\`.
pub async fn cut_video_to_gif(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    request: VideoGifRequest,
) -> Result<LocalConvertResult, String> {
    let info = inspect_cutter_video(&request.input_path).await?;
    let clip_duration = validate_trim_range(
        request.start_seconds,
        request.end_seconds,
        info.duration_seconds,
    )?;

    let width = request.width.unwrap_or(480).clamp(160, 1080);
    let fps = request.fps.unwrap_or(12).clamp(5, 30);

    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, "gif"))?;
    let tag = format!(
        "{} [gif {}-{}]",
        info.stem,
        format_time_tag(request.start_seconds),
        format_time_tag(request.end_seconds)
    );
    let output_path = unique_output_path(&out_dir, &tag, "gif");

    let (_guard, cancel_token) = job_state.begin_job()?;
    let vf = format!(
        "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen=stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3"
    );

    let args = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-n".into(),
        "-loglevel".into(),
        "error".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        "-ss".into(),
        format!("{:.3}", request.start_seconds),
        "-t".into(),
        format!("{:.3}", clip_duration),
        "-i".into(),
        info.path.clone(),
        "-vf".into(),
        vf,
        "-loop".into(),
        "0".into(),
        output_path.to_string_lossy().into_owned(),
    ];

    if let Err(err) = run_cutter_ffmpeg(
        app,
        job_state,
        &cancel_token,
        args,
        clip_duration,
        &format!("Generating animated GIF ({width}px, {fps} fps)..."),
    )
    .await
    {
        let _ = fs::remove_file(&output_path);
        return Err(err);
    }

    Ok(LocalConvertResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_dir: out_dir.to_string_lossy().into_owned(),
        method: format!("Animated GIF ({width}px wide, {fps} fps)"),
    })
}

async fn run_cutter_ffmpeg(
    app: &AppHandle,
    job_state: &ActiveJobState,
    cancel_token: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    args: Vec<String>,
    clip_duration: f64,
    initial_status: &str,
) -> Result<(), String> {
    emit_progress(
        app,
        ConversionProgressEvent {
            stage: "converting".into(),
            percent: Some(0.0),
            speed: None,
            eta: None,
            status_line: initial_status.into(),
        },
    );

    let mut cmd = build_command("ffmpeg");
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Failed to start ffmpeg: {err}. Verify ffmpeg is on PATH."))?;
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

    let mut stderr_lines: Vec<String> = Vec::new();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut speed: Option<String> = None;

    while let Some((is_stderr, line)) = rx.recv().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_stderr {
            if stderr_lines.len() >= 12 {
                stderr_lines.remove(0);
            }
            stderr_lines.push(trimmed.to_string());
            continue;
        }

        if let Some(s) = trimmed.strip_prefix("speed=") {
            speed = Some(s.trim().to_string());
            continue;
        }

        if let Some(us_str) = trimmed.strip_prefix("out_time_us=") {
            if let Ok(us) = us_str.trim().parse::<f64>() {
                if clip_duration > 0.0 && last_emit.elapsed() >= Duration::from_millis(140) {
                    let pct = ((us / 1_000_000.0) / clip_duration * 100.0).clamp(0.0, 99.5);
                    let mut status_line = format!("{pct:.1}%");
                    if let Some(ref sp) = speed {
                        if sp != "N/A" && !sp.is_empty() {
                            status_line.push_str(&format!("  {sp}"));
                        }
                    }
                    emit_progress(
                        app,
                        ConversionProgressEvent {
                            stage: "converting".into(),
                            percent: Some(pct),
                            speed: speed.clone(),
                            eta: None,
                            status_line,
                        },
                    );
                    last_emit = Instant::now();
                }
            }
            continue;
        }

        if trimmed == "progress=end" {
            emit_progress(
                app,
                ConversionProgressEvent {
                    stage: "done".into(),
                    percent: Some(100.0),
                    speed: None,
                    eta: None,
                    status_line: "Export complete".into(),
                },
            );
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|err| format!("Failed while waiting for ffmpeg to exit: {err}"))?;
    job_state.set_pid(None);

    if cancel_token.load(Ordering::SeqCst) {
        return Err("Export cancelled.".into());
    }

    if !status.success() {
        let details = stderr_lines.join(" ").trim().to_string();
        return Err(if details.is_empty() {
            "ffmpeg failed to export this clip.".into()
        } else {
            format!("ffmpeg error: {details}")
        });
    }

    Ok(())
}

fn emit_progress(app: &AppHandle, event: ConversionProgressEvent) {
    let _ = app.emit(EVENT_CHANNEL, event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trim_ranges() {
        assert!((validate_trim_range(2.0, 10.5, 60.0).unwrap() - 8.5).abs() < 1e-6);
        assert!(validate_trim_range(-1.0, 5.0, 60.0).is_err());
        assert!(validate_trim_range(10.0, 10.0, 60.0).is_err());
        assert!(validate_trim_range(12.0, 8.0, 60.0).is_err());
        assert!(validate_trim_range(0.0, 99.0, 60.0).is_err());
    }

    #[test]
    fn formats_time_tags_cleanly() {
        assert_eq!(format_time_tag(0.0), "00m00s");
        assert_eq!(format_time_tag(65.4), "01m05s");
        assert_eq!(format_time_tag(3723.0), "1h02m03s");
    }
}
