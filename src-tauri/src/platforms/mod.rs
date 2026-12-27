//! Platform-specific media converter modules.
//! Implement `PlatformConverter` for each new platform and expose commands through `commands.rs`.

pub mod cutter;
mod direct;
pub mod facebook;
pub mod instagram;
pub mod local;
pub mod tiktok;
pub mod twitter;
pub mod youtube;

/// Shared contract for platform converters so each platform stays isolated under its own module.
pub trait PlatformConverter {
    /// Subfolder name under `<base_dir>\<platform>\<format>\`.
    #[allow(dead_code)]
    fn platform_key(&self) -> &'static str;

    /// Validates and normalizes an input URL for this platform before spawning `yt-dlp`.
    #[allow(dead_code)]
    fn validate_url(&self, raw_url: &str) -> Result<String, String>;
}
