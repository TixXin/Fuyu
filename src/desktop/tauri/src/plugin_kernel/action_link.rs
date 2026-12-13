use std::{thread, time::Duration};

use tauri::AppHandle;

pub(crate) use fuyu_kernel::plugin_kernel::action_link::{
    find_in_args, ActionOpen, ActionRequest, ACTION_IMPORT_EVENT,
};
use fuyu_kernel::plugin_kernel::action_link::{
    request_of, save_action_file_to_downloads, store_pending, take_pending,
};
#[cfg(target_os = "macos")]
use fuyu_kernel::plugin_kernel::action_link::split_opened_urls;

use super::market_link;
use crate::user_error::UserError;

const SETTINGS_SECTION: &str = "actions";
const COLD_START_DELAY: Duration = Duration::from_millis(1500);

pub(crate) fn init() {
    #[cfg(windows)]
    {
        if crate::dev_lane::lane().is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let command = format!("\"{}\" \"%1\"", exe.display());
        if let Err(error) = crate::win32::url_protocol::register_open_with(".json", "Fuyu.ActionFile", "Fuyu Action", &command) {
            eprintln!("could not offer Fuyu for older .fuyu-action.json files: {error}");
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (found, rest) = split_opened_urls(urls);
    if let Some(request) = found {
        open(app, request, market_link::is_cold_start());
    }
    rest
}

pub(crate) fn open(app: &AppHandle, request: ActionOpen, cold_start: bool) {
    store_pending(request);
    let app = app.clone();
    let spawned = thread::Builder::new().name("action-link".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        market_link::reveal_settings(&app, SETTINGS_SECTION, ACTION_IMPORT_EVENT);
    });
    if let Err(error) = spawned {
        eprintln!("could not open an action link: {error}");
    }
}

#[tauri::command]
pub(crate) async fn take_pending_action_import() -> Result<Option<ActionRequest>, UserError> {
    let Some(open) = take_pending() else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || request_of(open))
        .await
        .map_err(|error| error.to_string())?
        .map(Some)
}

#[tauri::command]
pub(crate) fn save_action_file(file_name: String, content: String) -> Result<String, UserError> {
    save_action_file_to_downloads(&file_name, &content)
}
