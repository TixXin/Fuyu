use std::path::PathBuf;

use tauri::{ipc::Response, AppHandle, Manager};

use crate::user_error::UserError;

pub use fuyu_kernel::agent_status::sound_packs::{SoundPack, SoundPackImport};
pub(crate) use fuyu_kernel::agent_status::sound_packs::{
    list_local_packs_in, resolve_pack_in, PACKS_DIR, PLUGINS_V3_DIR, PLUGINS_YML,
};

fn fuyu_home_dir(app: &AppHandle) -> Result<PathBuf, UserError> {
    crate::home_dir::fuyu_home(app.path())
        .map_err(|error| UserError::new("soundPack.noDataDir", "Could not find the app data folder.").detail(error))
}

#[tauri::command]
pub async fn list_sound_packs(app: AppHandle) -> Result<Vec<SoundPack>, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = fuyu_home_dir(&app)?;
        let disabled = crate::plugin_kernel::builtins::read_disabled(&home.join(PLUGINS_V3_DIR).join(PLUGINS_YML));
        Ok(fuyu_kernel::agent_status::sound_packs::list_packs_in_home(&home, &disabled))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn import_sound_pack(app: AppHandle, pack: SoundPackImport) -> Result<SoundPack, UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = fuyu_home_dir(&app)?;
        let pack = fuyu_kernel::agent_status::sound_packs::import_pack_in_home(&home, pack)?;
        crate::kernel::send(crate::kernel::events::Target::PluginHost, "sounds.packsChanged", serde_json::json!({}));
        Ok(pack)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn remove_sound_pack(app: AppHandle, id: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = fuyu_home_dir(&app)?;
        fuyu_kernel::agent_status::sound_packs::remove_pack_in_home(&home, &id)?;
        crate::kernel::send(crate::kernel::events::Target::PluginHost, "sounds.packsChanged", serde_json::json!({}));
        Ok(())
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn open_sound_pack_folder(app: AppHandle, id: String) -> Result<(), UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = fuyu_home_dir(&app)?;
        let disabled = crate::plugin_kernel::builtins::read_disabled(&home.join(PLUGINS_V3_DIR).join(PLUGINS_YML));
        let (_, dir) = fuyu_kernel::agent_status::sound_packs::resolve_pack_in_home(&home, &disabled, &id)?;
        tauri_plugin_opener::open_path(&dir, None::<&str>)
            .map_err(|error| UserError::new("soundPack.openFolder", "Could not open the folder.").detail(error))
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn read_sound_pack_file(app: AppHandle, id: String, file: String) -> Result<Response, UserError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, UserError> {
        let home = fuyu_home_dir(&app)?;
        let disabled = crate::plugin_kernel::builtins::read_disabled(&home.join(PLUGINS_V3_DIR).join(PLUGINS_YML));
        fuyu_kernel::agent_status::sound_packs::read_pack_file_in_home(&home, &disabled, &id, &file)
    })
    .await
    .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))??;
    Ok(Response::new(bytes))
}
