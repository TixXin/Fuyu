pub(crate) mod cli;
mod export;
mod format;
mod open;
mod rules;
#[cfg(test)]
mod tests;

use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use serde_json::Value;
use tauri::{AppHandle, Manager};

pub(crate) use open::{find_in_args, open, PendingProfile, ProfileOpen};

use crate::user_error::UserError;

const FILE_SUFFIX: &str = ".fuyu-profile";
const MAX_NAME_TRIES: u32 = 50;

fn write_unique(dir: &Path, stem: &str, content: &str) -> Result<PathBuf, UserError> {
    for attempt in 1..=MAX_NAME_TRIES {
        let name = if attempt == 1 { format!("{stem}{FILE_SUFFIX}") } else { format!("{stem} ({attempt}){FILE_SUFFIX}") };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(content.as_bytes())
                    .map_err(|error| UserError::new("file.write", format!("Could not write {}.", path.display())).arg("path", path.display().to_string()).detail(error))?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(UserError::new("file.create", format!("Could not create {}.", path.display())).arg("path", path.display().to_string()).detail(error));
            }
        }
    }
    Err(UserError::new("settingsBackup.tooManyNames", format!("Too many files named {stem} in {}.", dir.display())).arg("name", stem).arg("dir", dir.display().to_string()))
}

#[tauri::command]
pub(crate) async fn export_profile(app: AppHandle) -> Result<String, UserError> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| UserError::new("profile.noSettings", "Could not find Fuyu's data folder.").detail(error))?;
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let profile = export::build(&home, &version, &export::now())?;
        let content = format::render(&profile)?;
        let dir = crate::system::downloads_dir().ok_or_else(|| UserError::new("file.noDownloads", "The Downloads folder was not found."))?;
        std::fs::create_dir_all(&dir).map_err(|error| UserError::new("file.create", format!("Could not create {}.", dir.display())).arg("path", dir.display().to_string()).detail(error))?;
        write_unique(&dir, &format!("fuyu-{}", export::file_stamp()), &content).map(|path| path.to_string_lossy().into_owned())
    })
    .await
    .map_err(|error| UserError::new("internal", "Could not export the profile.").detail(error))?
}

#[tauri::command]
pub(crate) fn parse_profile(text: String) -> Result<Value, UserError> {
    format::parse(&text)
}

#[tauri::command]
pub(crate) async fn open_profile_file(app: AppHandle, path: String) -> Result<(), UserError> {
    let file = PathBuf::from(&path);
    let checked = file.clone();
    tauri::async_runtime::spawn_blocking(move || cli::check_file(&checked)).await.map_err(|error| UserError::new("internal", "Could not read the profile.").detail(error))??;
    open(&app, ProfileOpen::File(file), false);
    Ok(())
}

#[tauri::command]
pub(crate) async fn take_pending_profile() -> Result<Option<PendingProfile>, UserError> {
    open::take().await
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::profile::export_profile,
            crate::profile::parse_profile,
            crate::profile::open_profile_file,
            crate::profile::take_pending_profile,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
