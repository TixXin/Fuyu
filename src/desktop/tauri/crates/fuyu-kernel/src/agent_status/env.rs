use std::{
    collections::BTreeSet,
    env,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use fuyu_base::user_error::UserError;
use serde_json::Value;

use super::quota_prefs::AgentPushSettings;

pub struct AgentStatusShellEnv {
    pub dev_lane: fn() -> Option<u32>,
    pub real_home: fn() -> Option<PathBuf>,
    pub open_url: fn(&str) -> bool,
    pub is_browser: fn(&str, &str) -> bool,
    pub agent_switched_on: fn() -> bool,
    pub read_disabled_plugins: fn(&Path) -> BTreeSet<String>,
    pub emit_to_plugin_host: fn(&'static str, Value),
    pub notify_host_changed: fn(),
    pub wake_notices: fn(),
    pub game_quiet: fn() -> bool,
    pub send_bark: fn(&AgentPushSettings, String, String) -> Result<(), UserError>,
    pub apply_codex_proxy: fn(reqwest::ClientBuilder) -> Option<reqwest::ClientBuilder>,
    pub apply_prices_proxy: fn(reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, String>,
}

static SHELL_ENV: OnceLock<AgentStatusShellEnv> = OnceLock::new();

pub fn register_shell_env(shell_env: AgentStatusShellEnv) {
    let _ = SHELL_ENV.set(shell_env);
}

pub fn dev_lane() -> Option<u32> {
    SHELL_ENV.get().and_then(|shell| (shell.dev_lane)())
}

pub fn real_home() -> Option<PathBuf> {
    match SHELL_ENV.get() {
        Some(shell) => (shell.real_home)(),
        None => fuyu_base::home_dir::real_home_for("com.tixxin.fuyu"),
    }
}

pub fn open_url(url: &str) -> bool {
    SHELL_ENV.get().is_some_and(|shell| (shell.open_url)(url))
}

pub fn is_browser(app: &str, exe: &str) -> bool {
    SHELL_ENV.get().is_some_and(|shell| (shell.is_browser)(app, exe))
}

pub fn agent_switched_on() -> bool {
    SHELL_ENV.get().is_none_or(|shell| (shell.agent_switched_on)())
}

pub fn read_disabled_plugins(path: &Path) -> BTreeSet<String> {
    SHELL_ENV
        .get()
        .map_or_else(BTreeSet::new, |shell| (shell.read_disabled_plugins)(path))
}

pub fn emit_to_plugin_host(name: &'static str, payload: Value) {
    if let Some(shell) = SHELL_ENV.get() {
        (shell.emit_to_plugin_host)(name, payload);
    }
}

pub fn notify_host_changed() {
    if let Some(shell) = SHELL_ENV.get() {
        (shell.notify_host_changed)();
    }
}

pub fn wake_notices() {
    if let Some(shell) = SHELL_ENV.get() {
        (shell.wake_notices)();
    }
}

pub fn status_watch_running() -> bool {
    super::status_watch::is_running()
}

pub fn game_quiet() -> bool {
    SHELL_ENV.get().is_some_and(|shell| (shell.game_quiet)())
}

pub fn send_bark(settings: &AgentPushSettings, title: String, body: String) -> Result<(), UserError> {
    match SHELL_ENV.get() {
        Some(shell) => (shell.send_bark)(settings, title, body),
        None => Err(UserError::new("bark.noKey", "No Bark device key yet.")),
    }
}

pub fn apply_codex_proxy(builder: reqwest::ClientBuilder) -> Option<reqwest::ClientBuilder> {
    match SHELL_ENV.get() {
        Some(shell) => (shell.apply_codex_proxy)(builder),
        None => Some(builder),
    }
}

pub fn apply_prices_proxy(builder: reqwest::ClientBuilder) -> Result<reqwest::ClientBuilder, String> {
    match SHELL_ENV.get() {
        Some(shell) => (shell.apply_prices_proxy)(builder),
        None => Ok(builder),
    }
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
