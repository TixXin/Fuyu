use std::path::PathBuf;

pub use fuyu_kernel::pets::*;
use tauri::{AppHandle, Manager};

use crate::system::windows_home_dir;

#[tauri::command]
pub async fn list_pets(app: AppHandle) -> Result<Vec<PetInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut pets = list_pets_in(&pet_roots(&app));
        for pet in plugin_pets(&app) {
            if pets.iter().all(|known| !known.id.eq_ignore_ascii_case(&pet.info.id)) {
                pets.push(pet.info);
            }
        }
        Ok(pets)
    })
    .await
    .map_err(|error| format!("Failed to join the list pets task: {error}"))?
}

#[tauri::command]
pub async fn get_pet_spritesheet(app: AppHandle, id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let roots = pet_roots(&app);
        let plugins = plugin_pets(&app);
        read_spritesheet_with_plugins(&roots, &plugins, &id)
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

fn pet_roots(app: &AppHandle) -> Vec<(PetSource, PathBuf)> {
    let mut roots = Vec::new();
    if let Ok(dir) = crate::home_dir::fuyu_home(app.path()) {
        roots.push((PetSource::App, dir.join("pets")));
    }
    if let Ok(home) = windows_home_dir() {
        roots.push((PetSource::Codex, home.join(".codex").join("pets")));
    }
    roots
}

fn plugin_pets(app: &AppHandle) -> Vec<Pet> {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return Vec::new();
    };
    let plugins_root = home.join(PLUGINS_V3_DIR);
    let disabled = crate::plugin_kernel::builtins::read_disabled(&plugins_root.join(PLUGINS_YML));
    scan_plugin_pets_in(&plugins_root, &disabled)
}
