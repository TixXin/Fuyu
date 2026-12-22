use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_kernel::plugin_kernel::restricted as core;
use tauri::{Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::user_error::UserError;

static ASKING: AtomicBool = AtomicBool::new(false);

struct Asking;

impl Asking {
    fn start(id: &str) -> Result<Self, UserError> {
        if ASKING.swap(true, Ordering::SeqCst) {
            return Err(core::trust_failed(id, "another trust question is still open"));
        }
        Ok(Self)
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.store(false, Ordering::SeqCst);
    }
}

fn ask(window: &WebviewWindow, id: &str) -> Result<bool, UserError> {
    let _asking = Asking::start(id)?;
    let (title, body, confirm, cancel) = core::trust_confirm_text(&super::current_locale(), id);
    Ok(window
        .app_handle()
        .dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(confirm, cancel))
        .parent(window)
        .blocking_show())
}

#[tauri::command]
pub(crate) async fn set_plugin_trusted(window: WebviewWindow, id: String, trusted: bool) -> Result<bool, UserError> {
    core::require_settings_window(window.label())?;
    let dir = super::PLUGINS_DIR.get().ok_or_else(|| core::trust_failed(&id, "the plugin host is not running"))?;
    let file = dir.join(super::CONFIG);
    tauri::async_runtime::spawn_blocking(move || core::change_trust(&file, &id, trusted, || ask(&window, &id)))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
