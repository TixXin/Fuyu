mod state;
#[cfg(windows)]
mod windows;

#[cfg(test)]
mod tests;

use tauri::AppHandle;

pub use state::AppNoticesState;

use crate::user_error::UserError;

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const PLUGIN_ID: &str = "app-notices";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const LISTENER: &str = "listener";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const ARRIVED_EVENT: &str = "app-notices-arrived";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const CHANGED_EVENT: &str = "app-notices-changed";

pub fn init(app: &AppHandle) {
    #[cfg(windows)]
    windows::init(app);
    #[cfg(not(windows))]
    let _ = app;
}

#[tauri::command]
pub fn get_app_notices_state() -> Result<AppNoticesState, UserError> {
    #[cfg(windows)]
    {
        windows::state()
    }
    #[cfg(not(windows))]
    {
        Err(crate::user_error::unsupported())
    }
}

#[tauri::command]
pub async fn request_app_notices_access(app: AppHandle) -> Result<String, UserError> {
    #[cfg(windows)]
    {
        crate::toast_notifications::request_access(app).await.map(str::to_owned)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(crate::user_error::unsupported())
    }
}

#[tauri::command]
pub fn open_app_notices_settings(app: AppHandle, access: bool) -> Result<(), UserError> {
    #[cfg(windows)]
    {
        crate::toast_notifications::open_settings(&app, access)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, access);
        Err(crate::user_error::unsupported())
    }
}

#[tauri::command]
pub async fn open_notice_app(id: String) -> Result<(), UserError> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || windows::open_app(&id))
            .await
            .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(crate::user_error::unsupported())
    }
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::app_notices::get_app_notices_state,
            crate::app_notices::request_app_notices_access,
            crate::app_notices::open_app_notices_settings,
            crate::app_notices::open_notice_app,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
