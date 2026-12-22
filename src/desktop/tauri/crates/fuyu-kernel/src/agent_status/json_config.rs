use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Map, Value};

use super::{json_text, uninstall, write_text_file};

pub struct JsonConfig {
    path: PathBuf,
    name: String,
    text: Option<String>,
    pub value: Value,
}

impl JsonConfig {
    pub fn open(path: &Path, name: &str) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("Failed to read {name}: {error}")),
        };
        let value = match text.as_deref() {
            Some(text) if !is_blank(text) => json_text::parse(text).map_err(|error| format!("Failed to parse {name}: {error}"))?,
            _ => json!({}),
        };
        Ok(Self { path: path.to_path_buf(), name: name.to_string(), text, value })
    }

    pub fn open_filled(path: &Path, name: &str) -> Result<Option<Self>, String> {
        let config = Self::open(path, name)?;
        Ok(config.text.as_deref().is_some_and(|text| !is_blank(text)).then_some(config))
    }

    pub fn root(&mut self) -> Result<&mut Map<String, Value>, String> {
        self.value.as_object_mut().ok_or_else(|| format!("{} must contain a JSON object.", self.name))
    }

    pub fn save(&self) -> Result<(), String> {
        match self.changed()? {
            Some(next) => write_text_file(&self.path, &next),
            None => Ok(()),
        }
    }

    pub fn save_or_remove(&self, shell: &Value, keep: &Path) -> Result<(), String> {
        let Some(next) = self.changed()? else {
            return Ok(());
        };
        let empty = [&json!({}), shell].into_iter().any(|shell| json_text::is_only(&next, shell));
        uninstall::write_or_remove(&self.path, if empty { "" } else { &next }, keep)
    }

    fn changed(&self) -> Result<Option<String>, String> {
        let next = json_text::rewrite(self.text.as_deref().unwrap_or_default(), &self.value)
            .map_err(|error| format!("Failed to change {}: {error}", self.name))?;
        Ok((self.text.as_deref() != Some(next.as_str())).then_some(next))
    }
}

pub fn read_value(path: &Path) -> Option<Value> {
    json_text::parse(&fs::read_to_string(path).ok()?).ok()
}

fn is_blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}
