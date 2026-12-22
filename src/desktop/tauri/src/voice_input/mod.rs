mod background;
#[cfg_attr(target_os = "macos", path = "hotkey_macos.rs")]
mod hotkey;

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use fuyu_kernel::{
    events::{EventSink, Target},
    voice_input::{
        commands, download, model, session, wanted_shortcut, PLUGIN_ID, SHORTCUT_EVENT,
    },
};
pub use fuyu_kernel::voice_input::{
    model::VoiceModelStatus,
    session::{Published, Purpose},
};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::{home_dir::fuyu_home, kernel::settings::VOICE_INPUT_KEY, user_error::UserError};

const USER_AGENT: &str = concat!("Fuyu/", env!("CARGO_PKG_VERSION"), " (https://github.com/TixXin/fuyu)");

static APP: OnceLock<AppHandle> = OnceLock::new();

struct AppEventSink(AppHandle);

impl EventSink for AppEventSink {
    fn send(&self, _target: Target, name: &str, payload: Value) {
        let _ = self.0.emit(name, payload);
    }
}

fn events(app: &AppHandle) -> Arc<dyn EventSink> {
    Arc::new(AppEventSink(app.clone()))
}

fn root_dir(app: &AppHandle) -> Result<PathBuf, UserError> {
    fuyu_home(app.path())
        .map(|home| model::root_dir_in(&home))
        .map_err(|error| UserError::new("voiceInput.noDataDir", "Could not find the island's data folder.").detail(error))
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    hotkey::init(app);
    background::register();
}

pub(crate) fn is_enabled() -> bool {
    crate::plugin_kernel::builtins::is_enabled(PLUGIN_ID)
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    hotkey::refresh_later();
}

fn sync_shortcut() {
    hotkey::configure(wanted_shortcut(crate::kernel::settings().text(VOICE_INPUT_KEY)));
}

pub(crate) fn settings_changed(keys: &std::collections::BTreeSet<&'static str>) {
    if keys.contains(VOICE_INPUT_KEY) {
        sync_shortcut();
    }
}

pub(crate) fn quick_ask_gone() {
    session::cancel_in_background(Some(Purpose::Ask));
}

fn on_hotkey() {
    if !is_enabled() {
        return;
    }
    let Some(app) = APP.get().cloned() else { return };
    std::thread::spawn(move || {
        let _ = session::toggle(root_dir(&app), events(&app), None);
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
pub async fn voice_input_toggle(app: AppHandle, purpose: Option<Purpose>) -> Result<Option<u64>, UserError> {
    let plan = session::begin_toggle(purpose);
    if matches!(plan, session::TogglePlan::Busy) {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || session::run_toggle(plan, root_dir(&app), events(&app)))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn voice_input_cancel(purpose: Option<Purpose>, recording: Option<u64>) -> Result<(), UserError> {
    session::cancel(purpose, recording);
    Ok(())
}

#[tauri::command]
pub async fn voice_input_model_status(app: AppHandle) -> Result<VoiceModelStatus, UserError> {
    Ok(model::status(&root_dir(&app)?, download::is_downloading()))
}

#[tauri::command]
pub async fn voice_input_download_model(app: AppHandle) -> Result<VoiceModelStatus, UserError> {
    let root = root_dir(&app)?;
    download::download(root.clone(), USER_AGENT, events(&app)).await?;
    Ok(model::status(&root, false))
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
    commands::delete_model(&root_dir(&app)?)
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
