pub(crate) use fuyu_kernel::startup_trace::*;
use tauri::{AppHandle, Manager};

use crate::home_dir::fuyu_home;

pub(crate) fn attach_home(app: &AppHandle) {
    if !is_enabled() {
        return;
    }
    let Ok(home) = fuyu_home(app.path()) else {
        return;
    };
    attach_home_dir(&home);
}

#[tauri::command]
pub fn get_startup_trace_enabled(app: AppHandle) -> bool {
    is_enabled_in(fuyu_home(app.path()).ok().as_deref())
}

#[tauri::command]
pub async fn set_startup_trace_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let home = fuyu_home(app.path()).map_err(|error| error.to_string())?;
    set_enabled_in(&home, enabled)
}

#[tauri::command]
pub fn notify_island_first_frame() {
    release_first_frame_gate();
}

#[tauri::command]
pub async fn record_frontend_startup_trace(payload: FrontendStartupTracePayload) {
    record_frontend_payload(payload);
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::startup_trace::get_startup_trace_enabled,
            crate::startup_trace::set_startup_trace_enabled,
            crate::startup_trace::notify_island_first_frame,
            crate::startup_trace::record_frontend_startup_trace,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
