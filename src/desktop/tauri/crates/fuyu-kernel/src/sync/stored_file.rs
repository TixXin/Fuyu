use std::path::Path;

use serde::de::DeserializeOwned;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    Unreadable(String),
    Damaged(String),
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, LoadError> {
    let text = fuyu_base::fs_write::read_if_there(path).map_err(|error| LoadError::Unreadable(format!("Could not read {}: {error}", path.display())))?;
    let Some(text) = text else { return Ok(None) };
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map(Some)
        .map_err(|error| LoadError::Damaged(format!("{} is damaged: {error}", path.display())))
}
