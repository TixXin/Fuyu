pub mod accent_color;
pub mod agent_notifications;
pub mod app_usage;
pub mod browsers;
pub mod command_flags;
pub mod commands;
pub mod displays_awake;
pub mod download_mirrors;
pub mod foreground_app;
pub mod fullscreen;
pub mod keep_awake;
pub mod keep_awake_service;
pub mod keychain_access;
pub mod msix;
pub mod permissions;
pub mod power_mode;
pub mod proxy;
pub mod settings_backup;
#[cfg(windows)]
pub mod startup;
#[cfg(target_os = "macos")]
#[path = "startup_macos.rs"]
pub mod startup;
pub mod startup_command;
pub mod todo_export;
pub mod update;
pub mod update_backup;

use std::{env, path::PathBuf};

pub use command_flags::{CommandExt, CREATE_NO_WINDOW};

#[cfg(windows)]
pub fn downloads_dir() -> Option<PathBuf> {
    fuyu_platform::win32::known_folder::downloads()
}

#[cfg(windows)]
pub fn pictures_dir() -> Option<PathBuf> {
    fuyu_platform::win32::known_folder::pictures()
}

#[cfg(not(windows))]
pub fn pictures_dir() -> Option<PathBuf> {
    windows_home_dir().ok().map(|home| home.join("Pictures"))
}

#[cfg(windows)]
pub fn videos_dir() -> Option<PathBuf> {
    fuyu_platform::win32::known_folder::videos()
}

#[cfg(not(windows))]
pub fn videos_dir() -> Option<PathBuf> {
    windows_home_dir().ok().map(|home| home.join("Movies"))
}

#[cfg(not(windows))]
pub fn downloads_dir() -> Option<PathBuf> {
    windows_home_dir().ok().map(|home| home.join("Downloads"))
}

#[cfg(not(windows))]
pub fn windows_home_dir() -> Result<PathBuf, String> {
    env::var("HOME")
        .ok()
        .map(|home| home.trim().to_string())
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "Failed to resolve the user home directory.".to_string())
}

#[cfg(windows)]
pub fn windows_home_dir() -> Result<PathBuf, String> {
    if let Ok(user_profile) = env::var("USERPROFILE") {
        let user_profile = user_profile.trim();
        if !user_profile.is_empty() {
            return Ok(PathBuf::from(user_profile));
        }
    }

    match (env::var("HOMEDRIVE"), env::var("HOMEPATH")) {
        (Ok(home_drive), Ok(home_path)) if !home_drive.is_empty() && !home_path.is_empty() => {
            Ok(PathBuf::from(format!("{home_drive}{home_path}")))
        }
        _ => Err("Failed to resolve the Windows user profile directory.".to_string()),
    }
}
