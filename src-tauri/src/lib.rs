//! Canopy backend: the Git layer and the Tauri command handlers.

pub mod commands;
pub mod git;

use git::GitCli;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(GitCli::default())
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::git::git_version])
        .run(tauri::generate_context!())
        .expect("error while running the Canopy application");
}
