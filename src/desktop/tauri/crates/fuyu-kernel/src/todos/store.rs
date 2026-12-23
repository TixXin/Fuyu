use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use super::model::{validate, TodosFile, FILE_VERSION};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    Unreadable(String),
    Damaged(String),
    Newer(String),
}

impl LoadError {
    pub fn message(&self) -> &str {
        match self {
            Self::Unreadable(message) | Self::Damaged(message) | Self::Newer(message) => message,
        }
    }
}

pub fn load(path: &Path) -> Result<Option<TodosFile>, LoadError> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(LoadError::Unreadable(format!("Could not read {}: {error}", path.display()))),
    };
    let damaged = |error: String| LoadError::Damaged(format!("{} is damaged: {error}", path.display()));
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|error| damaged(error.to_string()))?;
    let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
    if version > u64::from(FILE_VERSION) {
        return Err(LoadError::Newer(format!(
            "{} was written by a newer Fuyu (format {version}).",
            path.display()
        )));
    }
    let file: TodosFile = serde_json::from_value(value).map_err(|error| damaged(error.to_string()))?;
    validate(&file.data).map_err(damaged)?;
    Ok(Some(file))
}

pub fn save(path: &Path, file: &TodosFile) -> Result<(), String> {
    validate(&file.data)?;
    let text = serde_json::to_string(file).map_err(|error| format!("Could not encode the todos: {error}"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    let temporary = path.with_extension("json.tmp");
    write_synced(&temporary, text.as_bytes(), false)?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        format!("Could not replace {}: {error}", path.display())
    })?;
    match load(path) {
        Ok(Some(read_back)) if read_back == *file => {}
        Err(error) => return Err(error.message().to_string()),
        Ok(_) => return Err(format!("{} did not read back as written.", path.display())),
    }
    write_backup(path, text.as_bytes());
    Ok(())
}

pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

pub fn refresh_backup(path: &Path) {
    let Ok(current) = fs::read(path) else {
        return;
    };
    if !fs::read(backup_path(path)).is_ok_and(|saved| saved == current) {
        write_backup(path, &current);
    }
}

fn write_backup(path: &Path, bytes: &[u8]) {
    let temporary = path.with_extension("json.bak.tmp");
    let written = write_synced(&temporary, bytes, false)
        .and_then(|()| fs::rename(&temporary, backup_path(path)).map_err(|error| error.to_string()));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        eprintln!("failed to back up {}: {error}", path.display());
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_synced(path, bytes, true)
}

fn write_synced(path: &Path, bytes: &[u8], create_new: bool) -> Result<(), String> {
    let fail = |error: std::io::Error| format!("Could not write {}: {error}", path.display());
    let mut options = OpenOptions::new();
    options.write(true);
    if create_new {
        options.create_new(true);
    } else {
        options.create(true).truncate(true);
    }
    let mut file: File = options.open(path).map_err(fail)?;
    file.write_all(bytes).map_err(fail)?;
    fuyu_base::fs_write::reach_disk(&file).map_err(fail)
}
