use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::json_config::{read_value, JsonConfig};
use super::uninstall::remove_file_if_exists;
use super::write_private_text_file;

pub struct StatuslineOrigin {
    pub settings_name: &'static str,
    pub next_file: &'static str,
    pub installed_file: &'static str,
    pub is_ours: fn(&str) -> bool,
}

fn same_file(left: &Path, right: &Path) -> bool {
    left == right || fs::canonicalize(left).is_ok_and(|left| fs::canonicalize(right).is_ok_and(|right| left == right))
}

impl StatuslineOrigin {
    fn recorded(&self, app_dir: &Path) -> Option<PathBuf> {
        let text = fs::read_to_string(app_dir.join(self.installed_file)).ok()?;
        Some(PathBuf::from(text.trim())).filter(|path| path.is_absolute())
    }

    pub fn record(&self, app_dir: &Path, settings: &Path) -> Result<(), String> {
        write_private_text_file(&app_dir.join(self.installed_file), &settings.to_string_lossy())
    }

    pub fn adopt_default(&self, app_dir: &Path, default_settings: &Path) -> Result<(), String> {
        let unplaced = app_dir.join(self.installed_file).exists() && self.recorded(app_dir).is_none();
        let wraps = || read_value(default_settings).and_then(|config| config["statusLine"]["command"].as_str().map(self.is_ours));
        if unplaced && wraps() == Some(true) {
            self.record(app_dir, default_settings)?;
        }
        Ok(())
    }

    fn next(&self, app_dir: &Path) -> Result<Option<String>, String> {
        let path = app_dir.join(self.next_file);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text.trim().to_string()).filter(|text| !text.is_empty())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("Failed to read {}: {error}", path.display())),
        }
    }

    fn restore(&self, settings: &Path, next: Option<&str>) -> Result<bool, String> {
        let Some(mut config) = JsonConfig::open_filled(settings, self.settings_name)? else {
            return Ok(false);
        };
        let Some(root) = config.value.as_object_mut() else {
            return Ok(false);
        };
        if !root.get("statusLine").and_then(|line| line["command"].as_str()).is_some_and(self.is_ours) {
            return Ok(false);
        }
        match (next, root.get_mut("statusLine")) {
            (Some(next), Some(Value::Object(line))) => {
                line.insert("command".into(), json!(next));
            }
            _ => {
                root.remove("statusLine");
            }
        }
        config.save_or_remove(&json!({}), settings.parent().unwrap_or(settings))?;
        Ok(true)
    }

    pub fn leave_previous(&self, settings: &Path, app_dir: &Path) -> Result<(), String> {
        match self.recorded(app_dir).filter(|previous| !same_file(previous, settings)) {
            Some(previous) => self
                .restore(&previous, self.next(app_dir)?.as_deref())
                .map(|_| ())
                .map_err(|error| format!("{}: {error}", previous.display())),
            None => Ok(()),
        }
    }

    pub fn uninstall(&self, settings: &Path, app_dir: &Path) -> Result<(), String> {
        let next = self.next(app_dir)?;
        self.leave_previous(settings, app_dir)?;
        let restored = self.restore(settings, next.as_deref())?;
        let marker = app_dir.join(self.installed_file);
        let unplaced = marker.exists() && self.recorded(app_dir).is_none();
        if unplaced && !restored && next.is_some() {
            return Ok(());
        }
        remove_file_if_exists(&app_dir.join(self.next_file))?;
        remove_file_if_exists(&marker)
    }
}
