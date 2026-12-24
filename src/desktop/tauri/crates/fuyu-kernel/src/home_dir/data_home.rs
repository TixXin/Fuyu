use serde::Serialize;
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use fuyu_base::{
    home_dir::{
        default_home,
        lock::{self, LOCK_FILE},
        portable_blocked, source, Source, POINTER_FILE,
    },
    user_error::UserError,
};

use super::{
    crash_notice::{new_crash, NewCrash},
    diagnostics::latest_crash_meta,
    migration::{self, copy_whole, holds_whole_data, State, STATE_FILE},
    panic_log::latest_crash_log,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataHome {
    home: String,
    default_home: String,
    source: Source,
    portable_blocked: Option<String>,
    crash_log: Option<String>,
    latest_crash_at_ms: Option<u64>,
    new_crash: Option<NewCrash>,
}

pub fn describe(home: &Path) -> DataHome {
    let crash_log = latest_crash_log(home).map(|path| path.display().to_string());
    let (_, latest_crash_at_ms) = latest_crash_meta(home);
    DataHome {
        home: home.display().to_string(),
        default_home: default_home().unwrap_or_default().display().to_string(),
        source: source(),
        portable_blocked: portable_blocked().map(|path| path.display().to_string()),
        crash_log,
        latest_crash_at_ms,
        new_crash: new_crash(home, crate::APP_VERSION),
    }
}

fn copy_into(from: &Path, to: &Path) -> io::Result<()> {
    copy_whole(from, to)?;
    for name in [LOCK_FILE, POINTER_FILE] {
        let _ = fs::remove_file(to.join(name));
    }
    Ok(())
}

fn typed(path: Option<&str>) -> Option<&str> {
    path.map(str::trim).filter(|value| !value.is_empty())
}

fn real_parts(path: &Path) -> Vec<String> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let found = path.ancestors().find_map(|existing| Some((fs::canonicalize(existing).ok()?, path.strip_prefix(existing).ok()?)));
    let mut real = path.clone();
    if let Some((existing, rest)) = found {
        real = existing;
        for part in rest.components() {
            if part == Component::ParentDir {
                real.pop();
            } else {
                real.push(part);
            }
        }
    }
    let ignores_case = cfg!(any(windows, target_os = "macos"));
    real.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .map(|part| if ignores_case { part.to_lowercase() } else { part })
        .collect()
}

fn overlap(left: &Path, right: &Path) -> bool {
    let (left, right) = (real_parts(left), real_parts(right));
    left.starts_with(&right) || right.starts_with(&left)
}

pub fn target(path: Option<&str>, home: &Path, source: Source) -> Result<PathBuf, UserError> {
    if source == Source::Env {
        return Err(UserError::new("home.envSet", "The home folder is set by FUYU_HOME.").arg("home", home.display().to_string()));
    }
    if source == Source::Portable {
        return Err(UserError::new("home.portable", "This portable copy keeps its data next to the program.").arg("home", home.display().to_string()));
    }
    let target = match typed(path) {
        Some(value) => PathBuf::from(value),
        None => default_home().ok_or_else(|| UserError::new("home.notAbsolute", "Enter a full folder path."))?,
    };
    if !target.is_absolute() {
        return Err(UserError::new("home.notAbsolute", "Enter a full folder path."));
    }
    if overlap(&target, home) {
        return Err(UserError::new("home.overlaps", "The new folder is the current data folder, or one is inside the other."));
    }
    Ok(target)
}

fn copy_and_point(from: &Path, app_data: &Path, target: &Path, path: Option<&str>) -> io::Result<()> {
    fs::create_dir_all(target)?;
    if !holds_whole_data(target) {
        copy_into(from, target)?;
    }
    let mut state: State = fs::read_to_string(target.join(STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    state.from = Some(from.display().to_string());
    state.hooks = false;
    state.todos = true;
    migration::write_state(target, &state)?;
    let pointer = app_data.join(POINTER_FILE);
    if typed(path).is_some() {
        fs::create_dir_all(app_data)?;
        let text = serde_json::to_string_pretty(&serde_json::json!({ "home": target.display().to_string() })).map_err(io::Error::other)?;
        fuyu_base::fs_write::replace_file_durably(&pointer, text.as_bytes())
    } else {
        match fs::remove_file(&pointer) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

pub fn move_to(from: &Path, app_data: &Path, target: &Path, path: Option<&str>) -> Result<(), UserError> {
    if target == from {
        return Ok(());
    }
    if let Some(holder) = lock::conflict(target) {
        return Err(UserError::new("home.inUse", "Another computer uses this folder.").arg("computer", holder.computer));
    }
    copy_and_point(from, app_data, target, path)
        .map_err(|error| UserError::new("home.copy", "Could not copy the data.").arg("path", target.display().to_string()).detail(error))
}

#[cfg(test)]
#[path = "data_home_tests.rs"]
mod tests;
