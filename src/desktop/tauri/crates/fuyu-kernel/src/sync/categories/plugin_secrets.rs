use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use super::Category;
use crate::{
    plugin_kernel::secrets::{self, Vault},
    sync::{config::SyncCategory, layout::Doc, Hlc},
};

const STAMPS_FILE: &str = "plugin-secrets-stamps.json";
const SALT_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stamp {
    digest: String,
    updated_at: Hlc,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stamps {
    #[serde(default)]
    salt: String,
    #[serde(default)]
    entries: BTreeMap<String, Stamp>,
    #[serde(default)]
    tombstones: BTreeMap<String, Hlc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Secret {
    plugin: String,
    name: String,
    value: String,
}

pub fn entry_id(plugin: &str, name: &str) -> String {
    format!("{plugin}#{name}")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn fresh_salt() -> Result<String, String> {
    let mut bytes = [0u8; SALT_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| format!("Could not make a random salt: {error}"))?;
    Ok(hex(&bytes))
}

fn digest(salt: &str, value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update([0]);
    hasher.update(value.as_bytes());
    hex(&hasher.finalize())
}

fn secret_of(value: &Value) -> Option<Secret> {
    let text = |field: &str| value.get(field).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
    Some(Secret { plugin: text("plugin")?, name: text("name")?, value: text("value")? })
}

pub struct PluginSecrets {
    index_home: PathBuf,
    stamps_file: PathBuf,
    vault: Box<dyn Vault>,
    tick: Box<dyn FnMut() -> Hlc>,
    loaded: Option<(BTreeMap<String, Secret>, Stamps)>,
}

impl PluginSecrets {
    pub fn new(index_home: &Path, state_dir: &Path, vault: Box<dyn Vault>) -> Self {
        let tick = || crate::sync::clock::with(|clock, wall| clock.tick(wall));
        Self::with(index_home, state_dir, vault, Box::new(tick))
    }

    fn with(index_home: &Path, state_dir: &Path, vault: Box<dyn Vault>, tick: Box<dyn FnMut() -> Hlc>) -> Self {
        Self { index_home: index_home.to_path_buf(), stamps_file: state_dir.join(STAMPS_FILE), vault, tick, loaded: None }
    }

    fn read_stamps(&self) -> Result<Stamps, String> {
        let mut stamps: Stamps = fs::read(&self.stamps_file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        if stamps.salt.is_empty() {
            stamps = Stamps { salt: fresh_salt()?, ..Stamps::default() };
        }
        Ok(stamps)
    }

    fn write_stamps(&self, stamps: &Stamps) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(stamps).map_err(|error| error.to_string())?;
        if let Some(dir) = self.stamps_file.parent() {
            fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
        }
        fuyu_base::fs_write::replace_file(&self.stamps_file, &bytes).map_err(|error| format!("Could not write {}: {error}", self.stamps_file.display()))
    }

    fn current(&self) -> Result<BTreeMap<String, Secret>, String> {
        let mut found = BTreeMap::new();
        for (plugin, names) in secrets::names_by_plugin(&self.index_home) {
            let service = secrets::service_of(&plugin);
            for name in names {
                let value = self.vault.get(&service, &name).map_err(|why| format!("Could not read the secret {name} of {plugin}: {why}"))?;
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    found.insert(entry_id(&plugin, &name), Secret { plugin: plugin.clone(), name, value });
                }
            }
        }
        Ok(found)
    }

    fn add_unlisted(&self, current: &mut BTreeMap<String, Secret>, stamps: &Stamps) -> Result<(), String> {
        for id in stamps.entries.keys() {
            let Some((plugin, name)) = id.split_once('#').filter(|_| !current.contains_key(id)) else { continue };
            let value = self.vault.get(&secrets::service_of(plugin), name).map_err(|why| format!("Could not read the secret {name} of {plugin}: {why}"))?;
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                current.insert(id.clone(), Secret { plugin: plugin.to_owned(), name: name.to_owned(), value });
            }
        }
        Ok(())
    }
}

impl Category for PluginSecrets {
    fn kind(&self) -> SyncCategory {
        SyncCategory::PluginSecrets
    }

    fn load(&mut self) -> Result<Option<Doc>, String> {
        let mut current = self.current()?;
        let mut stamps = self.read_stamps()?;
        self.add_unlisted(&mut current, &stamps)?;
        let before = stamps.clone();
        let salt = stamps.salt.clone();
        let mut doc = Doc::default();
        for (id, secret) in &current {
            let print = digest(&salt, &secret.value);
            let updated_at = match stamps.entries.get(id) {
                Some(stamp) if stamp.digest == print => stamp.updated_at.clone(),
                _ => {
                    let updated_at = (self.tick)();
                    stamps.entries.insert(id.clone(), Stamp { digest: print, updated_at: updated_at.clone() });
                    stamps.tombstones.remove(id);
                    updated_at
                }
            };
            doc.put(id.clone(), json!({ "plugin": secret.plugin, "name": secret.name, "value": secret.value }), updated_at);
        }
        let gone: Vec<String> = stamps.entries.keys().filter(|id| !current.contains_key(*id)).cloned().collect();
        for id in gone {
            stamps.entries.remove(&id);
            stamps.tombstones.insert(id, (self.tick)());
        }
        doc.tombstones.clone_from(&stamps.tombstones);
        if stamps != before {
            self.write_stamps(&stamps)?;
        }
        self.loaded = Some((current, stamps));
        Ok(Some(doc))
    }

    fn store(&mut self, merged: &Doc) -> Result<(), String> {
        let (current, stamps) = self.loaded.as_ref().ok_or("The plugin secrets were not loaded.")?;
        let mut failure = None;
        let mut next = Stamps { salt: stamps.salt.clone(), entries: BTreeMap::new(), tombstones: merged.tombstones.clone() };
        for (id, entry) in &merged.entries {
            let Some(secret) = secret_of(&entry.value).filter(|secret| entry_id(&secret.plugin, &secret.name) == *id) else { continue };
            if current.get(id).map(|kept| &kept.value) != Some(&secret.value) {
                if let Err(error) = secrets::set_in(&self.index_home, self.vault.as_ref(), &secret.plugin, &secret.name, &secret.value) {
                    failure.get_or_insert(error.to_string());
                    continue;
                }
            }
            next.entries.insert(id.clone(), Stamp { digest: digest(&next.salt, &secret.value), updated_at: entry.updated_at.clone() });
        }
        for (id, secret) in current {
            if merged.entries.contains_key(id) {
                continue;
            }
            if let Err(error) = secrets::remove_in(&self.index_home, self.vault.as_ref(), &secret.plugin, &secret.name) {
                failure.get_or_insert(error.to_string());
                if let Some(stamp) = stamps.entries.get(id) {
                    next.entries.insert(id.clone(), stamp.clone());
                }
            }
        }
        self.write_stamps(&next)?;
        failure.map_or(Ok(()), Err)
    }

    fn base(&self, merged: &Doc) -> Doc {
        let mut base = merged.clone();
        for entry in base.entries.values_mut() {
            if let Some(object) = entry.value.as_object_mut() {
                object.remove("value");
            }
        }
        base
    }
}

#[cfg(test)]
#[path = "plugin_secrets_tests.rs"]
mod tests;
