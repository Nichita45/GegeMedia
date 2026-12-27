use crate::models::{ConversionProgressEvent, ConvertResult};
use crate::platforms::youtube;
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

/// Shared subprocess runner for direct single-item converters (Facebook, Instagram).
/// Keeps `yt-dlp` execution, CP1252-safe stdio decoding, cancellation, and progress emission consistent.
#[allow(clippy::too_many_arguments)]
pub async fn run_direct_conversion<F>(
    app: &AppHandle,
    job_state: &ActiveJobState,
    out_dir: &PathBuf,
    args: Vec<String>,
    event_channel: &str,
    title_marker: &str,
    final_path_marker: &str,
    initial_status: &str,
    humanize_error: F,
) -> Result<ConvertResult, String>
where
    F: Fn(&str, &str) -> String,
{
    let (_guard, cancel_token) = job_state.begin_job()?;

    let _ = app.emit(
        event_channel,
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

        if let Some(t) = trimmed.strip_prefix(title_marker) {
            title = Some(t.trim().to_string());
            continue;
        }

        if let Some(path) = trimmed.strip_prefix(final_path_marker) {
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

        if let Some(existing) = youtube::parse_already_downloaded_path(trimmed) {
            already_existed = true;
            if final_path.is_none() {
                final_path = Some(existing);
            }
            let _ = app.emit(
                event_channel,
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
            let _ = app.emit(
                event_channel,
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

        if let Some(merged) = youtube::parse_merger_destination(trimmed) {
            final_path = Some(merged);
            let _ = app.emit(
                event_channel,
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
            let _ = app.emit(
                event_channel,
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

        if let Some(progress) = youtube::parse_download_progress(trimmed) {
            if last_emit.elapsed() >= Duration::from_millis(120) || progress.percent == Some(100.0) {
                let _ = app.emit(event_channel, progress);
                last_emit = Instant::now();
            }
            continue;
        }

        if trimmed.starts_with("[download] Destination:") {
            let _ = app.emit(
                event_channel,
                ConversionProgressEvent {
                    stage: "downloading".into(),
                    percent: Some(0.0),
                    speed: None,
                    eta: None,
                    status_line: "Downloading stream...".into(),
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
        return Err(humanize_error(&combined, "Download failed."));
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
