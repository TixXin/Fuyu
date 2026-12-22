use std::{collections::BTreeMap, fs, io, path::Path};

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{is_settings_file, keys_of, merge::merge, original, switches::Switches, FILE_NAME};
use crate::{
    settings::UPDATE_CHANNEL_KEY,
    sync::{
        clock,
        settings_meta::{self, SettingsMeta},
    },
};

pub const DAMAGED_FILE: &str = "settings.json.damaged";
const THIS_COMPUTER_KEYS: [&str; 1] = [UPDATE_CHANNEL_KEY];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingChange {
    pub key: String,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedSettings {
    pub keys: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Default)]
pub struct Commit {
    pub saved: SavedSettings,
    pub written: Option<String>,
}

enum Stored {
    Missing,
    Damaged,
    Good { file: Map<String, Value>, keys: Map<String, Value> },
}

fn load(home: &Path) -> Result<Stored, String> {
    let path = home.join(FILE_NAME);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Stored::Missing),
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };
    let text = String::from_utf8(bytes).unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}');
    if !is_settings_file(text) {
        return Ok(Stored::Damaged);
    }
    match (serde_json::from_str(text), keys_of(text)) {
        (Ok(file), Some(keys)) => Ok(Stored::Good { file, keys }),
        _ => Ok(Stored::Damaged),
    }
}

pub fn current_keys(home: &Path) -> Result<Option<Map<String, Value>>, String> {
    Ok(match load(home)? {
        Stored::Good { keys, .. } => Some(keys),
        Stored::Missing | Stored::Damaged => None,
    })
}

fn known(key: &str) -> bool {
    settings_meta::whitelist().keys.contains_key(key)
}

fn shown(keys: &Map<String, Value>) -> SavedSettings {
    let texts = keys
        .iter()
        .filter(|(key, _)| known(key))
        .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())));
    SavedSettings { keys: Some(texts.collect()) }
}

pub fn commit(
    home: &Path,
    changes: &[SettingChange],
    complete: bool,
    switches: Option<&Switches>,
) -> Result<Commit, String> {
    if let Some(change) = changes.iter().find(|change| !known(&change.key) && !THIS_COMPUTER_KEYS.contains(&change.key.as_str())) {
        return Err(format!("{} is not a setting.", change.key));
    }
    let stored = load(home)?;
    let damaged = matches!(stored, Stored::Damaged);
    let (file, old) = match stored {
        Stored::Good { file, keys } if !complete => (file, Some(keys)),
        Stored::Missing | Stored::Damaged if complete => (Map::new(), None),
        _ => return Ok(Commit::default()),
    };
    let mut keys = old.clone().unwrap_or_default();
    for change in changes {
        let current = keys.get(&change.key).and_then(Value::as_str);
        match merge(current, change.before.as_deref(), change.after.as_deref()) {
            Some(value) => keys.insert(change.key.clone(), Value::String(value)),
            None => keys.remove(&change.key),
        };
    }
    if let Some(switches) = switches {
        switches.write_into(&mut keys);
    }
    let saved = shown(&keys);
    if old.as_ref() == Some(&keys) {
        return Ok(Commit { saved, written: None });
    }
    if damaged {
        fs::copy(home.join(FILE_NAME), home.join(DAMAGED_FILE))
            .map_err(|error| format!("Could not keep the damaged settings file: {error}"))?;
    }
    let meta_path = home.join(settings_meta::FILE_NAME);
    let meta = settings_meta::load(&meta_path);
    clock::observe(settings_meta::all(&meta));
    let next = clock::with(|clock, wall| {
        settings_meta::restamp(settings_meta::whitelist(), old.as_ref(), &keys, &meta, clock, wall)
    });
    let written = write(home, file, keys, || {
        if next != meta || !meta_path.exists() {
            if let Err(error) = settings_meta::save(&meta_path, &next) {
                eprintln!("could not save {}: {error}", meta_path.display());
            }
        }
        Ok(())
    })?;
    Ok(Commit { saved, written: Some(written) })
}

pub fn store(
    home: &Path,
    expected: &Map<String, Value>,
    keys: Map<String, Value>,
    meta: &SettingsMeta,
) -> Result<String, String> {
    let file = match load(home)? {
        Stored::Good { file, keys } if keys == *expected => file,
        Stored::Good { .. } => return Err("The settings changed while syncing; trying again later.".into()),
        Stored::Missing | Stored::Damaged => return Err(format!("{FILE_NAME} is not readable.")),
    };
    clock::observe(settings_meta::all(meta));
    write(home, file, keys, || settings_meta::save(&home.join(settings_meta::FILE_NAME), meta))
}

fn write(
    home: &Path,
    mut file: Map<String, Value>,
    keys: Map<String, Value>,
    stamp: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    file.insert("app".into(), json!("fuyu"));
    file.insert("version".into(), json!(1));
    file.insert("exportedAt".into(), json!(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)));
    file.insert("keys".into(), Value::Object(keys));
    let text = serde_json::to_string_pretty(&Value::Object(file)).map_err(|error| error.to_string())? + "\n";
    if !is_settings_file(&text) {
        return Err("The settings are too large to save.".into());
    }
    original::keep_file(home)
        .map_err(|error| format!("Could not keep a copy of the settings from before the upgrade: {error}"))?;
    fuyu_base::fs_write::replace_file(&home.join(FILE_NAME), text.as_bytes()).map_err(|error| error.to_string())?;
    stamp()?;
    Ok(text)
}
