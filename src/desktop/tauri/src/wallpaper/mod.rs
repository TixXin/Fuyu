use std::sync::OnceLock;

use fuyu_kernel::wallpaper::{load, watch, Wallpapers, WALLPAPER_CHANGED_EVENT};
use tauri::{AppHandle, Emitter};

static APP: OnceLock<AppHandle> = OnceLock::new();

fn announce_change() {
    if let Some(app) = APP.get() {
        let _ = app.emit(WALLPAPER_CHANGED_EVENT, ());
    }
}

#[tauri::command]
pub async fn get_wallpapers(app: AppHandle) -> Option<Wallpapers> {
    if APP.set(app).is_ok() {
        watch(announce_change);
    }
    tauri::async_runtime::spawn_blocking(load).await.ok().flatten()
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)* crate::wallpaper::get_wallpapers,] $($rest)*)
    };
}
pub(crate) use tauri_commands;
