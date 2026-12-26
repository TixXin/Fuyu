use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{builtins_file, soundness, Builtin, Kind};

pub const SWITCHES_FILE: &str = "builtin-switches.json";
const SWITCHES_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Switch {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub config: Map<String, Value>,
}

pub type Switches = BTreeMap<String, Switch>;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct FoundSwitch {
    pub enabled: Option<bool>,
    pub config: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct Reading {
    pub intact: bool,
    pub certain: bool,
    pub found: BTreeMap<String, FoundSwitch>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub switches: Switches,
    pub guessed: bool,
}

pub fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn read_lossy(file: &Path) -> std::io::Result<String> {
    std::fs::read(file).map(|bytes| without_mark(&String::from_utf8_lossy(&bytes)).to_owned())
}

pub fn read(text: &str) -> Reading {
    let text = without_mark(text);
    if builtins_file::shape(text) == builtins_file::Shape::Empty {
        return Reading { intact: true, certain: true, found: BTreeMap::new() };
    }
    let Some(blocks) = soundness::blocks(text) else { return Reading::default() };
    let sound: String = blocks.iter().filter(|block| block.sound).map(|block| format!("{}\n", block.text.trim_end())).collect();
    let configs = builtins_file::configs(&sound);
    let mut reading = Reading { intact: true, certain: true, found: BTreeMap::new() };
    for block in &blocks {
        let Some(id) = block.id.clone() else {
            reading.intact &= block.sound;
            reading.certain &= block.sound;
            continue;
        };
        let enabled = match block.disabled.as_deref() {
            None if block.sound => Some(true),
            None => None,
            Some(value) => builtins_file::flag(value).map(|disabled| !disabled),
        };
        let config = block.sound.then(|| configs.get(&id).cloned().unwrap_or_default().into_iter().collect());
        reading.intact &= block.sound;
        reading.found.insert(id, FoundSwitch { enabled, config });
    }
    reading
}

pub fn resolve(catalog: &[Builtin], reading: &Reading, known: &Switches) -> Resolved {
    let mut guessed = false;
    let switches = catalog
        .iter()
        .map(|plugin| {
            let (found, known) = (reading.found.get(&plugin.id), known.get(&plugin.id));
            let enabled = match (found.and_then(|found| found.enabled), known) {
                _ if plugin.kind == Kind::Essential => true,
                (Some(enabled), _) => enabled,
                (None, _) if found.is_none() && reading.intact => true,
                (None, Some(known)) => known.enabled,
                (None, None) if found.is_none() && reading.certain => true,
                (None, None) => {
                    guessed = true;
                    !(plugin.guarded || plugin.default_off)
                }
            };
            let config = match found.and_then(|found| found.config.as_ref()) {
                Some(config) => config.clone().into_iter().collect(),
                None if found.is_none() && reading.intact => Map::new(),
                None if known.is_none() && (found.is_some() || !reading.certain) => plugin.off_when_unread.iter().map(|key| (key.clone(), Value::Bool(false))).collect(),
                None => known.map(|known| known.config.clone()).unwrap_or_default(),
            };
            (plugin.id.clone(), Switch { enabled, config })
        })
        .collect();
    Resolved { switches, guessed }
}

pub fn keep_off(catalog: &[Builtin], switches: &mut Switches, known: &Switches, text: &str) {
    let unread = builtins_file::unread_configs(without_mark(text));
    for plugin in catalog.iter().filter(|plugin| !plugin.off_when_unread.is_empty()) {
        let Some(switch) = switches.get_mut(&plugin.id) else { continue };
        for key in &plugin.off_when_unread {
            let was_off = known.get(&plugin.id).is_some_and(|known| known.config.get(key) == Some(&Value::Bool(false)));
            if !switch.config.contains_key(key) && (was_off || unread.contains(&plugin.id)) {
                switch.config.insert(key.clone(), Value::Bool(false));
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedSwitches {
    version: u32,
    plugins: Switches,
}

fn savable(switches: &Switches) -> Switches {
    let plain = |config: &Map<String, Value>| config.iter().filter(|(_, value)| value.is_boolean() || value.is_number()).map(|(key, value)| (key.clone(), value.clone())).collect();
    switches.iter().map(|(id, switch)| (id.clone(), Switch { enabled: switch.enabled, config: plain(&switch.config) })).collect()
}

pub fn load(file: &Path) -> Switches {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<SavedSwitches>(&text).ok())
        .filter(|saved| saved.version == SWITCHES_VERSION)
        .map(|saved| saved.plugins)
        .unwrap_or_default()
}

pub fn save(file: &Path, switches: &Switches) -> Result<(), String> {
    let plugins = savable(switches);
    if load(file) == plugins {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string_pretty(&SavedSwitches { version: SWITCHES_VERSION, plugins }).map_err(|error| error.to_string())?;
    fuyu_base::fs_write::replace_file(file, format!("{text}\n").as_bytes()).map_err(|error| error.to_string())
}

pub fn disabled(switches: &Switches) -> BTreeSet<String> {
    switches.iter().filter(|(_, switch)| !switch.enabled).map(|(id, _)| id.clone()).collect()
}

pub fn configs(switches: &Switches) -> BTreeMap<String, Map<String, Value>> {
    switches.iter().map(|(id, switch)| (id.clone(), switch.config.clone())).collect()
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
