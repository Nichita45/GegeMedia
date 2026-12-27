use crate::models::{
    ConversionProgressEvent, LocalConvertRequest, LocalConvertResult, LocalFileInfo,
    LocalMediaCategory,
};
use crate::paths::{ensure_dir, platform_format_dir, unique_output_path};
use crate::process::{build_command, decode_output_bytes, ActiveJobState};
use image::codecs::avif::AvifEncoder;
use image::codecs::bmp::BmpEncoder;
use image::codecs::gif::GifEncoder;
use image::codecs::ico::IcoEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, ImageEncoder, ImageReader, Rgb, RgbImage, RgbaImage};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

pub const PLATFORM_KEY: &str = "local";
const EVENT_CHANNEL: &str = "local-conversion-progress";

pub const VIDEO_EXTENSIONS: [&str; 5] = ["mp4", "mkv", "mov", "webm", "avi"];
pub const VIDEO_TARGETS: [&str; 4] = ["mp4", "mkv", "mov", "webm"];
pub const AUDIO_EXTENSIONS: [&str; 5] = ["mp3", "wav", "flac", "m4a", "ogg"];
pub const IMAGE_EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff", "ico", "avif",
];

/// Classifies a lowercase extension (without leading dot) into video, audio, or image.
pub fn classify_extension(ext: &str) -> Option<LocalMediaCategory> {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if VIDEO_EXTENSIONS.contains(&lower.as_str()) {
        Some(LocalMediaCategory::Video)
    } else if AUDIO_EXTENSIONS.contains(&lower.as_str()) {
        Some(LocalMediaCategory::Audio)
    } else if IMAGE_EXTENSIONS.contains(&lower.as_str()) {
        Some(LocalMediaCategory::Image)
    } else {
        None
    }
}

/// Validates that `target` is a supported conversion target for `(category, input_ext)`.
pub fn validate_target_format(
    category: LocalMediaCategory,
    input_ext: &str,
    target_raw: &str,
) -> Result<String, String> {
    let input = input_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let target = target_raw.trim().trim_start_matches('.').to_ascii_lowercase();

    if target.is_empty() {
        return Err("Select a target output format.".into());
    }
    if target == input {
        return Err(format!("The file is already a .{input} file."));
    }

    match category {
        LocalMediaCategory::Video => {
            if VIDEO_TARGETS.contains(&target.as_str()) || AUDIO_EXTENSIONS.contains(&target.as_str())
            {
                Ok(target)
            } else {
                Err(format!(
                    "Cannot convert video .{input} to .{target}."
                ))
            }
        }
        LocalMediaCategory::Audio => {
            if AUDIO_EXTENSIONS.contains(&target.as_str()) {
                Ok(target)
            } else {
                Err(format!(
                    "Cannot convert audio .{input} to .{target}."
                ))
            }
        }
        LocalMediaCategory::Image => {
            if IMAGE_EXTENSIONS.contains(&target.as_str()) {
                Ok(target)
            } else {
                Err(format!(
                    "Cannot convert image .{input} to .{target}."
                ))
            }
        }
    }
}

/// Inspects a local file path and verifies it exists and has a supported media/image extension.
pub fn inspect_local_file(raw_path: &str) -> Result<LocalFileInfo, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Choose a local file first.".into());
    }

    let path = PathBuf::from(trimmed);
    let metadata = fs::metadata(&path)
        .map_err(|err| format!("Could not read file '{}': {err}", path.display()))?;
    if !metadata.is_file() {
        return Err("Please select a regular file, not a folder.".into());
    }

    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let category = classify_extension(&extension).ok_or_else(|| {
        if extension.is_empty() {
            "File has no extension. Supported types include video, audio, and image files.".to_string()
        } else {
            format!("Unsupported file type '.{extension}'.")
        }
    })?;

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .to_string();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("converted")
        .to_string();

    Ok(LocalFileInfo {
        path: path.to_string_lossy().into_owned(),
        file_name,
        stem,
        extension,
        size_bytes: metadata.len(),
        category,
    })
}

/// Dispatches local conversion to the native Rust `image` crate for still images
/// or to `ffmpeg` for video/audio inputs.
pub async fn convert_local_file(
    app: &AppHandle,
    job_state: &ActiveJobState,
    base_dir: &Path,
    request: LocalConvertRequest,
) -> Result<LocalConvertResult, String> {
    let info = inspect_local_file(&request.input_path)?;
    let target = validate_target_format(info.category, &info.extension, &request.target_format)?;
    let out_dir = ensure_dir(&platform_format_dir(base_dir, PLATFORM_KEY, &target))?;
    let output_path = unique_output_path(&out_dir, &info.stem, &target);

    match info.category {
        LocalMediaCategory::Image => {
            let quality = request.quality.unwrap_or(90).clamp(1, 100);
            convert_image_native(app, job_state, &info, &target, &out_dir, &output_path, quality)
                .await
        }
        LocalMediaCategory::Video | LocalMediaCategory::Audio => {
            convert_media_ffmpeg(
                app,
                job_state,
                &info,
                &target,
                &out_dir,
                &output_path,
                request.fast_stream_copy,
            )
            .await
        }
    }
}

/// Converts a still image natively using the `image` crate (no `ffmpeg` required for standard formats).
/// Composites alpha channels onto white when saving to non-alpha targets (`jpg`, `jpeg`, `bmp`).
async fn convert_image_native(
    app: &AppHandle,
    job_state: &ActiveJobState,
    info: &LocalFileInfo,
    target: &str,
    out_dir: &Path,
    output_path: &Path,
    quality: u8,
) -> Result<LocalConvertResult, String> {
    let (_guard, cancel_token) = job_state.begin_job()?;

    emit_progress(
        app,
        ConversionProgressEvent {
            stage: "converting".into(),
            percent: Some(15.0),
            speed: None,
            eta: None,
            status_line: format!("Decoding .{} image...", info.extension),
        },
    );

    let input_path = PathBuf::from(&info.path);
    let input_ext = info.extension.clone();
    let target_owned = target.to_string();
    let output_owned = output_path.to_path_buf();

    let method = tokio::task::spawn_blocking(move || -> Result<String, String> {
        let decoded = load_image_with_avif_fallback(&input_path, &input_ext)?;
        if cancel_token.load(Ordering::SeqCst) {
            return Err("Conversion cancelled.".into());
        }
        encode_image_to_target(&decoded, &target_owned, &output_owned, quality)
    })
    .await
    .map_err(|err| format!("Image conversion task panicked: {err}"))??;

    emit_progress(
        app,
        ConversionProgressEvent {
            stage: "done".into(),
            percent: Some(100.0),
            speed: None,
            eta: None,
            status_line: format!("Saved .{target} image"),
        },
    );

    Ok(LocalConvertResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_dir: out_dir.to_string_lossy().into_owned(),
        method,
    })
}

fn load_image_with_avif_fallback(input_path: &Path, input_ext: &str) -> Result<DynamicImage, String> {
    match ImageReader::open(input_path)
        .map_err(|err| format!("Failed to open image: {err}"))?
        .with_guessed_format()
        .map_err(|err| format!("Failed to inspect image format: {err}"))?
        .decode()
    {
        Ok(img) => Ok(img),
        Err(err) if input_ext == "avif" => decode_avif_via_ffmpeg(input_path)
            .map_err(|ff_err| format!("Could not decode AVIF image ({err}; fallback: {ff_err})")),
        Err(err) => Err(format!("Failed to decode .{input_ext} image: {err}")),
    }
}

/// Pure-Rust `image 0.25` encodes AVIF via `ravif` without requiring `dav1d`/C toolchains.
/// If reading an `.avif` file fails, decode its first frame via `ffmpeg` to PNG bytes in memory.
fn decode_avif_via_ffmpeg(input_path: &Path) -> Result<DynamicImage, String> {
    let mut cmd = std::process::Command::new("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::process::CREATE_NO_WINDOW);
    }
    let output = cmd
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(input_path)
        .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"])
        .output()
        .map_err(|err| format!("ffmpeg unavailable for AVIF decode: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr.trim().to_string());
    }

    image::load_from_memory_with_format(&output.stdout, image::ImageFormat::Png)
        .map_err(|err| format!("Failed to decode PNG frame from ffmpeg: {err}"))
}

/// Composites an RGBA image onto a solid white RGB background (`255, 255, 255`).
pub fn composite_onto_white(rgba: &RgbaImage) -> RgbImage {
    let (w, h) = rgba.dimensions();
    let mut out = RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let alpha = px[3] as f32 / 255.0;
        let inv = 1.0 - alpha;
        let r = (px[0] as f32 * alpha + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
        let g = (px[1] as f32 * alpha + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
        let b = (px[2] as f32 * alpha + 255.0 * inv).round().clamp(0.0, 255.0) as u8;
        out.put_pixel(x, y, Rgb([r, g, b]));
    }
    out
}

fn encode_image_to_target(
    img: &DynamicImage,
    target: &str,
    output_path: &Path,
    quality: u8,
) -> Result<String, String> {
    let file = File::create(output_path)
        .map_err(|err| format!("Failed to create output file '{}': {err}", output_path.display()))?;
    let mut writer = BufWriter::new(file);

    let result = match target {
        "jpg" | "jpeg" => {
            let rgb = composite_onto_white(&img.to_rgba8());
            let (w, h) = rgb.dimensions();
            JpegEncoder::new_with_quality(&mut writer, quality)
                .encode(rgb.as_raw(), w, h, ColorType::Rgb8.into())
                .map(|_| format!("Native image (JPEG quality {quality})"))
        }
        "bmp" => {
            let rgb = composite_onto_white(&img.to_rgba8());
            let (w, h) = rgb.dimensions();
            BmpEncoder::new(&mut writer)
                .encode(rgb.as_raw(), w, h, ColorType::Rgb8.into())
                .map(|_| "Native image (BMP)".to_string())
        }
        "png" => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            PngEncoder::new(&mut writer)
                .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
                .map(|_| "Native image (PNG)".to_string())
        }
        "webp" => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            WebPEncoder::new_lossless(&mut writer)
                .encode(rgba.as_raw(), w, h, ColorType::Rgba8.into())
                .map(|_| "Native image (WebP lossless)".to_string())
        }
        "avif" => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            AvifEncoder::new_with_speed_quality(&mut writer, 6, quality)
                .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
                .map(|_| format!("Native image (AVIF quality {quality})"))
        }
        "gif" => {
            let rgba = img.to_rgba8();
            let mut encoder = GifEncoder::new(&mut writer);
            encoder
                .encode_frame(image::Frame::new(rgba))
                .map(|_| "Native image (GIF, single frame)".to_string())
        }
        "tiff" => {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            TiffEncoder::new(&mut writer)
                .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
                .map(|_| "Native image (TIFF)".to_string())
        }
        "ico" => {
            let resized = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, FilterType::Lanczos3)
            } else {
                img.clone()
            };
            let rgba = resized.to_rgba8();
            let (w, h) = rgba.dimensions();
            IcoEncoder::new(&mut writer)
                .write_image(rgba.as_raw(), w, h, ColorType::Rgba8.into())
                .map(|_| {
                    if img.width() > 256 || img.height() > 256 {
                        format!("Native image (ICO resized to {w}x{h})")
                    } else {
                        "Native image (ICO)".to_string()
                    }
                })
        }
        other => return Err(format!("Unsupported image target '.{other}'.")),
    };

    if result.is_err() {
        let _ = fs::remove_file(output_path);
    }
    result.map_err(|err| format!("Failed to encode .{target}: {err}"))
}

/// Converts a local video or audio file via `ffmpeg` with optional fast stream copy (`-c copy`)
/// and automatic fallback to standard re-encoding if stream copy is incompatible.
async fn convert_media_ffmpeg(
    app: &AppHandle,
    job_state: &ActiveJobState,
    info: &LocalFileInfo,
    target: &str,
    out_dir: &Path,
    output_path: &Path,
    fast_stream_copy: bool,
) -> Result<LocalConvertResult, String> {
    let (_guard, cancel_token) = job_state.begin_job()?;
    let duration_secs = probe_duration_seconds(Path::new(&info.path)).await;

    let is_audio_target = AUDIO_EXTENSIONS.contains(&target);
    let can_try_copy =
        fast_stream_copy && info.category == LocalMediaCategory::Video && !is_audio_target;

    if can_try_copy {
        let copy_args = build_copy_args(&info.path, output_path, target);
        match run_ffmpeg_job(
            app,
            job_state,
            &cancel_token,
            copy_args,
            duration_secs,
            "Fast stream copy (-c copy)...",
        )
        .await
        {
            Ok(()) => {
                return Ok(LocalConvertResult {
                    output_path: output_path.to_string_lossy().into_owned(),
                    output_dir: out_dir.to_string_lossy().into_owned(),
                    method: "Fast stream copy (no re-encoding)".into(),
                });
            }
            Err(_) if cancel_token.load(Ordering::SeqCst) => {
                let _ = fs::remove_file(output_path);
                return Err("Conversion cancelled.".into());
            }
            Err(_) => {
                // Remove partial container before retrying with a compatible re-encode.
                let _ = fs::remove_file(output_path);
                emit_progress(
                    app,
                    ConversionProgressEvent {
                        stage: "converting".into(),
                        percent: Some(0.0),
                        speed: None,
                        eta: None,
                        status_line: "Stream copy incompatible — re-encoding...".into(),
                    },
                );
            }
        }
    }

    let encode_args = build_reencode_args(&info.path, output_path, info.category, target)?;
    let status_label = if is_audio_target {
        format!("Converting audio to .{target}...")
    } else {
        format!("Re-encoding video to .{target}...")
    };

    if let Err(err) = run_ffmpeg_job(
        app,
        job_state,
        &cancel_token,
        encode_args,
        duration_secs,
        &status_label,
    )
    .await
    {
        let _ = fs::remove_file(output_path);
        return Err(err);
    }

    let method = if target == "mp3" {
        "Re-encoded to MP3 (192 kbps)".into()
    } else if is_audio_target {
        format!("Re-encoded audio (.{target})")
    } else if can_try_copy {
        "Re-encoded (fallback after stream copy)".into()
    } else {
        format!("Re-encoded video (.{target})")
    };

    Ok(LocalConvertResult {
        output_path: output_path.to_string_lossy().into_owned(),
        output_dir: out_dir.to_string_lossy().into_owned(),
        method,
    })
}

fn build_copy_args(input: &str, output: &Path, target: &str) -> Vec<String> {
    let mut args = vec![
        "-hide_banner",
        "-nostdin",
        "-n",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-i",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<String>>();

    args.push(input.to_string());
    args.extend(
        ["-map", "0:v?", "-map", "0:a?", "-c", "copy"]
            .into_iter()
            .map(String::from),
    );
    if matches!(target, "mp4" | "mov") {
        args.push("-movflags".into());
        args.push("+faststart".into());
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

fn build_reencode_args(
    input: &str,
    output: &Path,
    category: LocalMediaCategory,
    target: &str,
) -> Result<Vec<String>, String> {
    let mut args = vec![
        "-hide_banner",
        "-nostdin",
        "-n",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-i",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<String>>();

    args.push(input.to_string());

    if AUDIO_EXTENSIONS.contains(&target) {
        if category == LocalMediaCategory::Video {
            args.push("-vn".into());
        }
        match target {
            "mp3" => args.extend(["-c:a", "libmp3lame", "-b:a", "192k"].into_iter().map(String::from)),
            "wav" => args.extend(["-c:a", "pcm_s16le"].into_iter().map(String::from)),
            "flac" => args.extend(["-c:a", "flac"].into_iter().map(String::from)),
            "m4a" => args.extend(["-c:a", "aac", "-b:a", "192k"].into_iter().map(String::from)),
            "ogg" => args.extend(["-c:a", "libvorbis", "-q:a", "5"].into_iter().map(String::from)),
            _ => return Err(format!("Unsupported audio target '.{target}'.")),
        }
    } else {
        match target {
            "mp4" | "mov" => {
                args.extend(
                    [
                        "-c:v", "libx264", "-preset", "medium", "-crf", "22", "-pix_fmt",
                        "yuv420p", "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
                    ]
                    .into_iter()
                    .map(String::from),
                );
            }
            "mkv" => {
                args.extend(
                    [
                        "-c:v", "libx264", "-preset", "medium", "-crf", "22", "-c:a", "aac",
                        "-b:a", "192k",
                    ]
                    .into_iter()
                    .map(String::from),
                );
            }
            "webm" => {
                args.extend(
                    [
                        "-c:v", "libvpx-vp9", "-crf", "32", "-b:v", "0", "-c:a", "libopus",
                        "-b:a", "128k",
                    ]
                    .into_iter()
                    .map(String::from),
                );
            }
            _ => return Err(format!("Unsupported video target '.{target}'.")),
        }
    }

    args.push(output.to_string_lossy().into_owned());
    Ok(args)
}

async fn run_ffmpeg_job(
    app: &AppHandle,
    job_state: &ActiveJobState,
    cancel_token: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    args: Vec<String>,
    duration_secs: Option<f64>,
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
            if let (Ok(us), Some(total)) = (us_str.trim().parse::<f64>(), duration_secs) {
                if total > 0.0 && last_emit.elapsed() >= Duration::from_millis(140) {
                    let pct = ((us / 1_000_000.0) / total * 100.0).clamp(0.0, 99.5);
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
                    status_line: "Complete".into(),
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
        return Err("Conversion cancelled.".into());
    }

    if !status.success() {
        let details = stderr_lines.join(" ").trim().to_string();
        if details.is_empty() {
            return Err("ffmpeg failed to convert this file.".into());
        }
        return Err(format!("ffmpeg error: {details}"));
    }

    Ok(())
}

async fn probe_duration_seconds(path: &Path) -> Option<f64> {
    let mut cmd = build_command("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ])
    .arg(path)
    .stdout(Stdio::piped())
    .stderr(Stdio::null());

    let output = cmd.output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse::<f64>().ok().filter(|d| *d > 0.0)
}

fn emit_progress(app: &AppHandle, event: ConversionProgressEvent) {
    let _ = app.emit(EVENT_CHANNEL, event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn classifies_all_supported_extensions() {
        assert_eq!(classify_extension("mp4"), Some(LocalMediaCategory::Video));
        assert_eq!(classify_extension("MKV"), Some(LocalMediaCategory::Video));
        assert_eq!(classify_extension("flac"), Some(LocalMediaCategory::Audio));
        assert_eq!(classify_extension("avif"), Some(LocalMediaCategory::Image));
        assert_eq!(classify_extension("webp"), Some(LocalMediaCategory::Image));
        assert_eq!(classify_extension("exe"), None);
    }

    #[test]
    fn validates_target_formats_properly() {
        assert!(validate_target_format(LocalMediaCategory::Video, "mp4", "mkv").is_ok());
        assert!(validate_target_format(LocalMediaCategory::Video, "mp4", "mp3").is_ok());
        assert!(validate_target_format(LocalMediaCategory::Video, "mp4", "mp4").is_err());
        assert!(validate_target_format(LocalMediaCategory::Video, "mp4", "png").is_err());

        assert!(validate_target_format(LocalMediaCategory::Audio, "wav", "mp3").is_ok());
        assert!(validate_target_format(LocalMediaCategory::Audio, "wav", "mp4").is_err());

        assert!(validate_target_format(LocalMediaCategory::Image, "jpg", "jpeg").is_ok());
        assert!(validate_target_format(LocalMediaCategory::Image, "png", "png").is_err());
        assert!(validate_target_format(LocalMediaCategory::Image, "png", "avif").is_ok());
    }

    #[test]
    fn composites_transparent_pixels_onto_white() {
        let mut rgba = RgbaImage::new(2, 1);
        rgba.put_pixel(0, 0, Rgba([0, 0, 0, 0])); // fully transparent -> white
        rgba.put_pixel(1, 0, Rgba([255, 0, 0, 128])); // ~50% red -> light pink

        let rgb = composite_onto_white(&rgba);
        assert_eq!(rgb.get_pixel(0, 0), &Rgb([255, 255, 255]));
        assert_eq!(rgb.get_pixel(1, 0).0[0], 255);
        assert!(rgb.get_pixel(1, 0).0[1] >= 125 && rgb.get_pixel(1, 0).0[1] <= 129);
        assert!(rgb.get_pixel(1, 0).0[2] >= 125 && rgb.get_pixel(1, 0).0[2] <= 129);
    }

    #[test]
    fn converts_transparent_png_to_jpg_and_ico() {
        let mut rgba = RgbaImage::new(320, 160);
        for p in rgba.pixels_mut() {
            *p = Rgba([0, 0, 0, 0]);
        }
        let img = DynamicImage::ImageRgba8(rgba);

        let temp_dir = std::env::temp_dir().join(format!("mediadeck_img_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);

        let jpg_path = temp_dir.join("out.jpg");
        encode_image_to_target(&img, "jpg", &jpg_path, 90).unwrap();
        let decoded_jpg = ImageReader::open(&jpg_path).unwrap().decode().unwrap().to_rgb8();
        assert_eq!(decoded_jpg.get_pixel(10, 10), &Rgb([255, 255, 255]));

        let ico_path = temp_dir.join("out.ico");
        let method = encode_image_to_target(&img, "ico", &ico_path, 90).unwrap();
        assert!(method.contains("256x128"));
        assert!(ico_path.exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
