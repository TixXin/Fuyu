use std::path::PathBuf;

pub use fuyu_kernel::pets::*;
use tauri::{AppHandle, Manager};

use crate::system::windows_home_dir;

fn pet_paths(app: &AppHandle) -> (Vec<(PetSource, PathBuf)>, Option<PathBuf>) {
    let mut roots = Vec::new();
    let plugins_root = match crate::home_dir::fuyu_home(app.path()) {
        Ok(dir) => {
            roots.push((PetSource::App, dir.join("pets")));
            Some(dir.join(PLUGINS_V3_DIR))
        }
        Err(_) => None,
    };
    if let Ok(home) = windows_home_dir() {
        roots.push((PetSource::Codex, home.join(".codex").join("pets")));
    }
    (roots, plugins_root)
}

#[tauri::command]
pub async fn list_pets(app: AppHandle) -> Result<Vec<PetInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (roots, plugins_root) = pet_paths(&app);
        Ok(list_all_in(&roots, plugins_root.as_deref()))
    })
    .await
    .map_err(|error| format!("Failed to join the list pets task: {error}"))?
}

#[tauri::command]
pub async fn get_pet_spritesheet(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (roots, plugins_root) = pet_paths(&app);
        read_spritesheet_all_in(&roots, plugins_root.as_deref(), &id)
    })
    .await
    .map_err(|error| format!("Failed to join the pet spritesheet task: {error}"))?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::pets::list_pets,
            crate::pets::get_pet_spritesheet,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
