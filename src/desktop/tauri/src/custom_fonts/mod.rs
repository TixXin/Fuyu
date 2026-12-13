use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

pub use fuyu_kernel::custom_fonts::*;
use tauri::{ipc::Response, AppHandle, Emitter, Manager};

use crate::user_error::UserError;

fn fonts_dir(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(app.path())
        .map(|dir| dir.join(FONTS_DIR))
        .map_err(|error| UserError::new("customFont.noDataDir", "Could not find the app data folder.").detail(error))
}

#[tauri::command]
pub async fn list_custom_fonts(app: AppHandle) -> Result<Vec<CustomFont>, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = fonts_dir(&app)?;
        Ok(list_fonts_in(&dir))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn import_custom_font(app: AppHandle, font: CustomFontImport) -> Result<CustomFont, UserError> {
    let emit_app = app.clone();
    let imported = tauri::async_runtime::spawn_blocking(move || {
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or_default();
        let dir = fonts_dir(&app)?;
        import_font_in(&dir, font, now_ms)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    let _ = emit_app.emit(CUSTOM_FONTS_CHANGED, ());
    Ok(imported)
}

#[tauri::command]
pub async fn remove_custom_font(app: AppHandle, id: String) -> Result<(), UserError> {
    let emit_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = fonts_dir(&app)?;
        remove_font_in(&dir, &id)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    let _ = emit_app.emit(CUSTOM_FONTS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub async fn read_custom_font_file(app: AppHandle, id: String) -> Result<Response, UserError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let dir = fonts_dir(&app)?;
        read_font_bytes_in(&dir, &id)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub async fn open_custom_fonts_folder(app: AppHandle) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = fonts_dir(&app)?;
        fs::create_dir_all(&dir).map_err(|error| {
            UserError::new("file.create", format!("Could not create {}.", dir.display()))
                .arg("path", dir.display().to_string())
                .detail(error)
        })?;
        tauri_plugin_opener::open_path(&dir, None::<&str>)
            .map_err(|error| UserError::new("customFont.openFolder", "Could not open the fonts folder.").detail(error))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn list_system_fonts() -> Result<Vec<SystemFont>, UserError> {
    tauri::async_runtime::spawn_blocking(installed_font_families)
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::custom_fonts::list_custom_fonts,
            crate::custom_fonts::import_custom_font,
            crate::custom_fonts::remove_custom_font,
            crate::custom_fonts::read_custom_font_file,
            crate::custom_fonts::open_custom_fonts_folder,
            crate::custom_fonts::list_system_fonts,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
