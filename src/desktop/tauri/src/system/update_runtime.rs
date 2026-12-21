use std::sync::{Mutex, MutexGuard, OnceLock};

pub(super) use fuyu_kernel::system::update::runtime::Stage;
use fuyu_kernel::system::update::runtime::{Runtime, UpdateSnapshot, STATE_EVENT};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::Update;

use crate::user_error::UserError;

static RUNTIME: OnceLock<Mutex<Runtime<Update>>> = OnceLock::new();

fn state() -> MutexGuard<'static, Runtime<Update>> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::new()))
        .lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn change<T>(app: &AppHandle, update: impl FnOnce(&mut Runtime<Update>) -> Result<T, UserError>) -> Result<T, UserError> {
    let (result, snapshot) = {
        let mut runtime = state();
        let result = update(&mut runtime)?;
        runtime.snapshot.revision += 1;
        (result, runtime.snapshot.clone())
    };
    let _ = app.emit(STATE_EVENT, snapshot);
    crate::tray_menu::push_state(app);
    super::update_background::wake();
    Ok(result)
}

#[tauri::command]
pub fn updater_state() -> UpdateSnapshot {
    state().snapshot.clone()
}
