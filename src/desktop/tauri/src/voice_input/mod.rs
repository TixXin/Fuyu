mod background;
#[cfg_attr(target_os = "macos", path = "capture_macos.rs")]
mod capture;
mod download;
mod engine;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;
mod model;
mod session;

use std::sync::OnceLock;

use fuyu_kernel::voice_input::packs;
use tauri::AppHandle;

use crate::{kernel::settings::VOICE_INPUT_KEY, user_error::UserError};

pub use model::VoiceModelStatus;
pub use session::{Published, Purpose};

pub(crate) const PLUGIN_ID: &str = "voice-input";
pub(crate) const SHORTCUT_EVENT: &str = "voice-input-shortcut-status";

static APP: OnceLock<AppHandle> = OnceLock::new();

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    hotkey::init(app);
    background::register(app);
}

pub(crate) fn is_enabled() -> bool {
    crate::plugin_kernel::builtins::is_enabled(PLUGIN_ID)
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    hotkey::refresh_later();
}

const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+Space";
const MAX_SHORTCUT_CHARS: usize = 64;

fn wanted_shortcut(raw: Option<&str>) -> Option<String> {
    let saved = raw.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok());
    let shortcut = saved
        .as_ref()
        .and_then(|value| value.get("shortcut"))
        .and_then(serde_json::Value::as_str)
        .filter(|shortcut| shortcut.encode_utf16().count() <= MAX_SHORTCUT_CHARS)
        .unwrap_or(DEFAULT_SHORTCUT)
        .trim();
    (!shortcut.is_empty()).then(|| shortcut.to_owned())
}

fn sync_shortcut() {
    hotkey::configure(wanted_shortcut(crate::kernel::settings().text(VOICE_INPUT_KEY)));
}

pub(crate) fn settings_changed(keys: &std::collections::BTreeSet<&'static str>) {
    if keys.contains(VOICE_INPUT_KEY) {
        sync_shortcut();
    }
}

fn on_hotkey() {
    if !is_enabled() {
        return;
    }
    let Some(app) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        let _ = session::toggle(&app, None);
    });
}

#[tauri::command]
pub fn voice_input_state() -> Published {
    session::current()
}

#[tauri::command]
pub fn voice_input_shortcut_problem() -> Option<&'static str> {
    hotkey::problem()
}

#[tauri::command]
pub async fn voice_input_toggle(app: AppHandle, purpose: Option<Purpose>) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || session::toggle(&app, purpose))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn voice_input_cancel(app: AppHandle) -> Result<(), UserError> {
    session::stop(&app, false)
}

#[tauri::command]
pub async fn voice_input_model_status(app: AppHandle) -> Result<VoiceModelStatus, UserError> {
    Ok(model::status(&model::root_dir(&app)?, download::is_downloading()))
}

#[tauri::command]
pub async fn voice_input_download_model(app: AppHandle) -> Result<VoiceModelStatus, UserError> {
    download::download(app.clone()).await?;
    Ok(model::status(&model::root_dir(&app)?, false))
}

#[tauri::command]
pub fn voice_input_cancel_download() {
    download::cancel();
}

#[tauri::command]
pub async fn voice_input_delete_model(app: AppHandle) -> Result<VoiceModelStatus, UserError> {
    if download::is_downloading() {
        return Err(UserError::new("voiceInput.downloadBusy", "The speech model is already downloading."));
    }
    let _ = session::stop(&app, false);
    engine::unload();
    let root = model::root_dir(&app)?;
    model::remove(&root)?;
    Ok(model::status(&root, false))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::voice_input::voice_input_state,
            crate::voice_input::voice_input_shortcut_problem,
            crate::voice_input::voice_input_toggle,
            crate::voice_input::voice_input_cancel,
            crate::voice_input::voice_input_model_status,
            crate::voice_input::voice_input_download_model,
            crate::voice_input::voice_input_cancel_download,
            crate::voice_input::voice_input_delete_model,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
