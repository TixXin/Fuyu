use std::{collections::BTreeMap, fs, io, path::Path};

use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{
    is_settings_file, keys_of,
    merge::merge,
    newer_values::{self, NewerValues},
    original,
    switches::Switches,
    tuck_choices::{self, TuckChoices},
    FILE_NAME,
};
use crate::{
    settings::UPDATE_CHANNEL_KEY,
    sync::{
        categories::daily_widgets,
        clock,
        settings_meta::{self, SettingsMeta},
    },
};

pub const DAMAGED_FILE: &str = "settings.json.damaged";
const THIS_COMPUTER_KEYS: [&str; 1] = [UPDATE_CHANNEL_KEY];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SettingChange {
    pub key: String,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tidied: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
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

pub(super) enum Stored {
    Missing,
    Damaged,
    Good { file: Map<String, Value>, keys: Map<String, Value> },
}

pub(super) fn load(home: &Path) -> Result<Stored, String> {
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

fn with_what_the_page_already_had(old: &Map<String, Value>, changes: &[SettingChange]) -> Map<String, Value> {
    let mut from = old.clone();
    for change in changes.iter().filter(|change| change.key == daily_widgets::KEY) {
        let had = if change.found { &change.after } else { &change.before };
        if let Some(had) = had {
            from.entry(change.key.clone()).or_insert_with(|| Value::String(had.clone()));
        }
    }
    from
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
    let (mut file, old) = match stored {
        Stored::Good { file, keys } if !complete => (file, Some(keys)),
        Stored::Missing | Stored::Damaged if complete => (Map::new(), None),
        _ => return Ok(Commit::default()),
    };
    let mut keys = old.clone().unwrap_or_default();
    for change in changes {
        let current = keys.get(&change.key).and_then(Value::as_str);
        match merge(current, change.before.as_deref(), change.after.as_deref(), &change.tidied) {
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
    let meta = settings_meta::load(&meta_path)?;
    clock::observe(settings_meta::all(&meta));
    let times_from = old.as_ref().map(|old| with_what_the_page_already_had(old, changes));
    let next = clock::with(|clock, wall| {
        settings_meta::restamp(settings_meta::whitelist(), times_from.as_ref(), &keys, &meta, clock, wall)
    });
    let seen = changes.iter().filter_map(|change| Some((change.key.clone(), Value::String(change.before.clone()?)))).collect();
    newer_values::let_go(&mut file, &seen, &keys);
    let written = write(home, file, keys, &next, (Copy::AsItIs, Copy::AsItIs), || {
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
    let mut file = match load(home)? {
        Stored::Good { file, keys } if keys == *expected => file,
        Stored::Good { .. } => return Err("The settings changed while syncing; trying again later.".into()),
        Stored::Missing | Stored::Damaged => return Err(format!("{FILE_NAME} is not readable.")),
    };
    clock::observe(settings_meta::all(meta));
    newer_values::let_go(&mut file, expected, &keys);
    write(home, file, keys, meta, (Copy::AsItIs, Copy::AsItIs), || settings_meta::save(&home.join(settings_meta::FILE_NAME), meta))
}

pub(super) enum Copy<T> {
    AsItIs,
    Fresh,
    Held(Box<T>),
}

impl<T> Copy<T> {
    pub(super) fn until_confirmed(all_settled: bool, kept: T) -> Self {
        if all_settled {
            Self::Fresh
        } else {
            Self::Held(Box::new(kept))
        }
    }

    fn held(self, waiting: Option<T>) -> Option<T> {
        match self {
            Self::AsItIs => waiting,
            Self::Fresh => None,
            Self::Held(kept) => Some(*kept),
        }
    }
}

pub(super) fn rewrite(
    home: &Path,
    file: Map<String, Value>,
    keys: Map<String, Value>,
    meta: &SettingsMeta,
    copy: Copy<NewerValues>,
    tuck_copy: Copy<TuckChoices>,
) -> Result<String, String> {
    write(home, file, keys, meta, (copy, tuck_copy), || {
        if let Err(error) = settings_meta::save(&home.join(settings_meta::FILE_NAME), meta) {
            eprintln!("could not save the times of the settings put back: {error}");
        }
        Ok(())
    })
}

fn text_of(file: &Map<String, Value>) -> Result<String, String> {
    Ok(serde_json::to_string_pretty(file).map_err(|error| error.to_string())? + "\n")
}

fn write(
    home: &Path,
    mut file: Map<String, Value>,
    keys: Map<String, Value>,
    meta: &SettingsMeta,
    (copy, tuck_copy): (Copy<NewerValues>, Copy<TuckChoices>),
    stamp: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let exported_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    match copy.held(NewerValues::in_file(&file).filter(|kept| kept.waits(&file))).or_else(|| NewerValues::of(&keys, meta, &exported_at)) {
        Some(newer) => file.insert(newer_values::FIELD.into(), json!(newer)),
        None => file.remove(newer_values::FIELD),
    };
    match tuck_copy.held(TuckChoices::in_file(&file).filter(|kept| kept.waits(&file))).or_else(|| TuckChoices::of(&keys, &exported_at)) {
        Some(tuck) => file.insert(tuck_choices::FIELD.into(), json!(tuck)),
        None => file.remove(tuck_choices::FIELD),
    };
    file.insert("app".into(), json!("fuyu"));
    file.insert("version".into(), json!(1));
    file.insert("exportedAt".into(), json!(exported_at));
    file.insert("keys".into(), Value::Object(keys));
    let mut text = text_of(&file)?;
    if !is_settings_file(&text) && [newer_values::FIELD, tuck_choices::FIELD].map(|copy| file.remove(copy).is_some()).contains(&true) {
        text = text_of(&file)?;
    }
    if !is_settings_file(&text) {
        return Err("The settings are too large to save.".into());
    }
    original::keep_file(home)
        .map_err(|error| format!("Could not keep a copy of the settings from before the upgrade: {error}"))?;
    fuyu_base::fs_write::replace_file_durably(&home.join(FILE_NAME), text.as_bytes()).map_err(|error| error.to_string())?;
    stamp()?;
    Ok(text)
}
