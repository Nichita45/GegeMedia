mod commands;
mod config;
mod models;
mod paths;
mod platforms;
mod process;

use config::{default_base_output_dir, AppConfigState};
use process::ActiveJobState;
use tauri::Manager;

/// Configures and launches the GegeMedia Tauri v2 application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(ActiveJobState::default())
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| default_base_output_dir());
            app.manage(AppConfigState::load(config_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::check_dependencies,
            commands::get_settings,
            commands::set_output_directory,
            commands::reset_output_directory,
            commands::get_video_info,
            commands::get_playlist_preview,
            commands::convert_to_mp3,
            commands::convert_to_mp4,
            commands::convert_playlist,
            commands::convert_tiktok_to_mp3,
            commands::convert_tiktok_to_mp4,
            commands::convert_facebook_to_mp3,
            commands::convert_facebook_to_mp4,
            commands::convert_instagram_to_mp3,
            commands::convert_instagram_to_mp4,
            commands::convert_twitter_to_mp4,
            commands::convert_twitter_to_gif,
            commands::convert_twitter_to_mp3,
            commands::inspect_local_file,
            commands::convert_local_file,
            commands::inspect_cutter_video,
            commands::cut_video_to_mp4,
            commands::cut_video_to_gif,
            commands::cancel_conversion,
            commands::open_output_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GegeMedia Tauri application");
}
