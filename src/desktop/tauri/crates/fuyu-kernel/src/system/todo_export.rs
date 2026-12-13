use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

use super::windows_home_dir;

pub const TODO_DIR: &str = "todo";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTodoMarkdownResult {
    pub file_path: String,
}

pub fn save_todo_markdown(
    directory: String,
    date: String,
    content: String,
) -> Result<SaveTodoMarkdownResult, String> {
    let directory = directory.trim();

    if directory.is_empty() {
        return Err("Todo save path is empty.".to_string());
    }

    if !date.chars().all(|ch| ch.is_ascii_digit() || ch == '-') {
        return Err("Todo date contains invalid filename characters.".to_string());
    }

    let directory_path = PathBuf::from(directory);
    fs::create_dir_all(&directory_path).map_err(|error| error.to_string())?;

    let file_path = directory_path.join(format!("{date}.md"));
    fs::write(&file_path, content).map_err(|error| error.to_string())?;

    Ok(SaveTodoMarkdownResult {
        file_path: file_path.to_string_lossy().to_string(),
    })
}

pub fn legacy_default_directory() -> Result<PathBuf, String> {
    Ok(windows_home_dir()?.join("Documents").join("FocuSD"))
}

pub fn default_directory_for(home: &Path, app_data: &Path) -> Result<PathBuf, String> {
    if home == app_data {
        legacy_default_directory()
    } else {
        Ok(home.join(TODO_DIR))
    }
}
