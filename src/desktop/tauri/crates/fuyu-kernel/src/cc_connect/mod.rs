pub mod agents;
pub use agents::find_command;
pub mod background;
pub mod bots;
pub mod chats;
pub mod config_file;
pub mod feishu;
pub mod install;
pub mod local;
pub mod locate;
pub mod remote;
pub mod remote_feishu;
pub mod remote_install;
pub mod remote_project;
pub mod remote_run;
pub mod runner;
pub mod script;

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

use fuyu_base::user_error::UserError;

static APP_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(dir: PathBuf) {
    let _ = APP_DIR.set(dir);
    background::init();
}

pub fn app_dir() -> Option<&'static Path> {
    APP_DIR.get().map(PathBuf::as_path)
}

const MAX_TEXT_CHARS: usize = 16_000;

#[cfg(any(windows, target_os = "macos"))]
pub fn remote_proxy(host: &str) -> Option<String> {
    crate::ssh_tunnel::remote_proxy(host)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn remote_proxy(_host: &str) -> Option<String> {
    None
}

pub fn check_message(project: &str, session_key: &str, text: &str) -> Result<String, UserError> {
    let plain = |value: &str| !value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control);
    if !plain(project) || !plain(session_key) || !session_key.contains(':') {
        return Err(UserError::new("ccConnect.chat", "The cc-connect project or chat is not valid."));
    }
    if text.trim().is_empty() {
        return Err(UserError::new("ccConnect.emptyPush", "The push has no text."));
    }
    Ok(text.chars().take(MAX_TEXT_CHARS).collect())
}

pub fn join_error(error: impl std::fmt::Display) -> UserError {
    UserError::new("internal", "Something went wrong inside the island.").detail(error)
}
