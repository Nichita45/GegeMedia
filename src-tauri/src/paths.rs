use std::fs;
use std::path::{Component, Path, PathBuf};

/// Maximum length for sanitized Windows folder names to stay safely under MAX_PATH (260 chars).
const MAX_COMPONENT_LEN: usize = 64;

/// Returns `<base_dir>\<platform>\<format>`.
pub fn platform_format_dir(base_dir: &Path, platform: &str, format: &str) -> PathBuf {
    base_dir
        .join(sanitize_windows_component(platform, "media"))
        .join(sanitize_windows_component(format, "out"))
}

/// Creates the full directory tree if it does not already exist.
pub fn ensure_dir(path: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(path).map_err(|err| {
        format!(
            "Failed to create output directory '{}': {err}",
            path.display()
        )
    })?;
    Ok(path.to_path_buf())
}

/// Sanitizes an arbitrary title/identifier into a safe Windows directory name component.
pub fn sanitize_windows_component(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut prev_space = false;

    for ch in raw.chars() {
        let mapped = match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };

        if mapped.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(mapped);
            prev_space = false;
        }
    }

    // Trim trailing/leading spaces and dots (disallowed at the end of Windows folder names).
    let trimmed = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let mut truncated = if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.chars().take(MAX_COMPONENT_LEN).collect::<String>()
    };

    truncated = truncated
        .trim_end_matches(|c: char| c.is_whitespace() || c == '.')
        .to_string();

    if truncated.is_empty() {
        truncated = fallback.to_string();
    }

    if is_windows_reserved_name(&truncated) {
        truncated.push('_');
    }

    truncated
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Computes the playlist output folder:
/// `<base_dir>\<platform>\<format>\<sanitized_title> - <sanitized_id>\`
pub fn playlist_output_path(
    base_dir: &Path,
    platform: &str,
    format: &str,
    playlist_title: &str,
    playlist_id: &str,
) -> PathBuf {
    let safe_title = sanitize_windows_component(playlist_title, "Playlist");
    let safe_id = sanitize_windows_component(playlist_id, "unknown");
    let folder_name = format!("{safe_title} - {safe_id}");
    platform_format_dir(base_dir, platform, format).join(folder_name)
}

/// Ensures and returns the playlist output folder.
pub fn playlist_output_dir(
    base_dir: &Path,
    platform: &str,
    format: &str,
    playlist_title: &str,
    playlist_id: &str,
) -> Result<PathBuf, String> {
    let dir = playlist_output_path(base_dir, platform, format, playlist_title, playlist_id);
    ensure_dir(&dir)
}

/// Generates a non-overwriting file path inside `dir` by appending ` (1)`, ` (2)`, etc.
/// whenever `<stem>.<ext>` already exists.
pub fn unique_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let safe_stem = sanitize_windows_component(stem, "converted");
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let candidate = dir.join(format!("{safe_stem}.{clean_ext}"));
    if !candidate.exists() {
        return candidate;
    }

    for counter in 1..10_000u32 {
        let numbered = dir.join(format!("{safe_stem} ({counter}).{clean_ext}"));
        if !numbered.exists() {
            return numbered;
        }
    }

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    dir.join(format!("{safe_stem} ({ts}).{clean_ext}"))
}

/// Normalizes a requested path and verifies that it lives under the configured `base_dir`.
/// If a file path is provided, returns its parent directory.
pub fn resolve_openable_dir(base_dir: &Path, requested: &str) -> Result<PathBuf, String> {
    let trimmed = requested.trim();

    let candidate = if trimmed.is_empty() {
        base_dir.to_path_buf()
    } else {
        let p = PathBuf::from(trimmed);
        if p.is_absolute() {
            p
        } else {
            base_dir.join(p)
        }
    };

    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Refusing to open a path containing parent directory segments.".into());
    }

    if !is_within_base(&candidate, base_dir) {
        return Err(format!(
            "Only directories inside '{}' can be opened.",
            base_dir.display()
        ));
    }

    let target_dir = if candidate.is_file() {
        candidate
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| base_dir.to_path_buf())
    } else if !candidate.exists() && candidate.extension().is_some() {
        candidate
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| base_dir.to_path_buf())
    } else {
        candidate
    };

    ensure_dir(&target_dir)
}

fn is_within_base(candidate: &Path, base: &Path) -> bool {
    let cand_str = candidate
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let base_str = base
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();

    cand_str == base_str || cand_str.starts_with(&format!("{base_str}\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_invalid_windows_chars_and_dots() {
        let raw = r#"  My: Best/Worst* "Mix"? <2026> ... "#;
        assert_eq!(sanitize_windows_component(raw, "Fallback"), "My Best Worst Mix 2026");
    }

    #[test]
    fn guards_reserved_windows_names() {
        assert_eq!(sanitize_windows_component("CON", "Fallback"), "CON_");
        assert_eq!(sanitize_windows_component("nul.txt", "Fallback"), "nul.txt_");
        assert_eq!(sanitize_windows_component("...", "Fallback"), "Fallback");
    }

    #[test]
    fn enforces_output_base_containment() {
        let base = PathBuf::from(r"D:\converter_output");
        assert!(is_within_base(
            &PathBuf::from(r"D:\converter_output\youtube\mp3"),
            &base
        ));
        assert!(is_within_base(&base, &base));
        assert!(!is_within_base(&PathBuf::from(r"C:\Windows\System32"), &base));
        assert!(!is_within_base(
            &PathBuf::from(r"D:\converter_output_evil\youtube"),
            &base
        ));
    }

    #[test]
    fn rejects_parent_traversal_in_openable_dir() {
        let base = PathBuf::from(r"D:\converter_output");
        let res = resolve_openable_dir(&base, r"D:\converter_output\..\Windows");
        assert!(res.is_err());
    }

    #[test]
    fn generates_unique_output_path_with_counter() {
        let temp_dir = std::env::temp_dir().join(format!(
            "mediadeck_unique_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&temp_dir);
        let first = unique_output_path(&temp_dir, "sample", "png");
        assert_eq!(first.file_name().unwrap(), "sample.png");
        fs::write(&first, b"test").unwrap();

        let second = unique_output_path(&temp_dir, "sample", "png");
        assert_eq!(second.file_name().unwrap(), "sample (1).png");

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
