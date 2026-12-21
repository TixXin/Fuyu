use keyring::{Entry, Error as KeyringError};
use plugin_base::ServeError;
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, OnceLock},
};

pub const INDEX_FILE: &str = "plugin-secrets.json";
const SERVICE_PREFIX: &str = "com.tixxin.fuyu.plugin.";
const MAX_NAMES: usize = 32;
const MAX_NAME_LENGTH: usize = 64;
const MAX_PLUGIN_LENGTH: usize = 214;
const MAX_VALUE_LENGTH: usize = 8192;

static INDEX_LOCK: Mutex<()> = Mutex::new(());
static SERVICE_MAPPER: OnceLock<fn(&str) -> String> = OnceLock::new();

pub fn set_service_mapper(mapper: fn(&str) -> String) {
    let _ = SERVICE_MAPPER.set(mapper);
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct PluginSecretNames {
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct PluginSecretValue {
    pub value: Option<String>,
}

pub trait Vault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String>;
    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, service: &str, name: &str) -> Result<(), String>;
}

pub struct SystemVault;

impl Vault for SystemVault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        match Entry::new(service, name).map_err(|error| error.to_string())?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        Entry::new(service, name).and_then(|entry| entry.set_password(value)).map_err(|error| error.to_string())
    }

    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        match Entry::new(service, name).map_err(|error| error.to_string())?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

fn store_failed(method: &str, why: String) -> ServeError {
    ServeError::new("failed", format!("{method}: the system credential store refused: {why}"))
}

fn check_plugin(method: &str, plugin: &str) -> Result<(), ServeError> {
    let fits = (1..=MAX_PLUGIN_LENGTH).contains(&plugin.len())
        && plugin.chars().all(|c| c.is_ascii_alphanumeric() || "@/._~-".contains(c))
        && !plugin.starts_with(['.', '/'])
        && !plugin.contains("..");
    if fits {
        Ok(())
    } else {
        Err(ServeError::bad_params(method, "plugin is not a plugin id"))
    }
}

fn check_name(method: &str, name: &str) -> Result<(), ServeError> {
    let mut chars = name.chars();
    let fits = name.len() <= MAX_NAME_LENGTH
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if fits {
        Ok(())
    } else {
        Err(ServeError::bad_params(method, format!("name must be 1-{MAX_NAME_LENGTH} letters, digits, '.', '_' or '-', starting with a letter or digit")))
    }
}

pub fn service_of(plugin: &str) -> String {
    let base = format!("{SERVICE_PREFIX}{plugin}");
    match SERVICE_MAPPER.get() {
        Some(mapper) => mapper(&base),
        None => base,
    }
}

fn lock() -> MutexGuard<'static, ()> {
    INDEX_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn read_index(home: &Path) -> Map<String, Value> {
    fs::read_to_string(home.join(INDEX_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

fn names_in(index: &Map<String, Value>, plugin: &str) -> Vec<String> {
    let mut names: Vec<String> = index.get(plugin).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    names.sort();
    names.dedup();
    names
}

fn write_index(method: &str, home: &Path, mut index: Map<String, Value>, plugin: &str, names: &[String]) -> Result<(), ServeError> {
    if names.is_empty() {
        index.remove(plugin);
    } else {
        index.insert(plugin.to_string(), Value::from(names.to_vec()));
    }
    let text = serde_json::to_string_pretty(&Value::Object(index)).map_err(|error| ServeError::new("failed", format!("{method}: {error}")))?;
    fs::create_dir_all(home).map_err(|error| ServeError::new("failed", format!("{method}: could not create {}: {error}", home.display())))?;
    fuyu_base::fs_write::replace_file(&home.join(INDEX_FILE), format!("{text}\n").as_bytes()).map_err(|error| ServeError::new("failed", format!("{method}: could not write {INDEX_FILE}: {error}")))
}

pub fn names_by_plugin(home: &Path) -> Vec<(String, Vec<String>)> {
    let _guard = lock();
    let index = read_index(home);
    index.keys().filter(|plugin| check_plugin("pluginKernel.secretList", plugin).is_ok()).map(|plugin| (plugin.clone(), names_in(&index, plugin))).collect()
}

pub fn list_in(home: &Path, plugin: &str) -> Result<PluginSecretNames, ServeError> {
    check_plugin("pluginKernel.secretList", plugin)?;
    let _guard = lock();
    Ok(PluginSecretNames { names: names_in(&read_index(home), plugin) })
}

pub fn list_migrated_in(home: &Path, plugins_dir: &Path, plugin: &str) -> Result<PluginSecretNames, ServeError> {
    let mut names = list_in(home, plugin)?.names;
    let Some(old_id) = super::builtin_migration::renamed_source(plugin) else {
        return Ok(PluginSecretNames { names });
    };
    let legacy = {
        let _guard = lock();
        names_in(&read_index(home), old_id)
    };
    names.extend(legacy.into_iter().filter(|name| super::builtin_migration::legacy_secret_source(plugins_dir, plugin, name).is_some()));
    names.sort();
    names.dedup();
    Ok(PluginSecretNames { names })
}

pub fn get_in(vault: &dyn Vault, plugin: &str, name: &str) -> Result<PluginSecretValue, ServeError> {
    const METHOD: &str = "pluginKernel.secretGet";
    check_plugin(METHOD, plugin)?;
    check_name(METHOD, name)?;
    let value = vault.get(&service_of(plugin), name).map_err(|why| store_failed(METHOD, why))?;
    Ok(PluginSecretValue { value })
}

pub fn get_migrated_in(home: &Path, plugins_dir: &Path, vault: &dyn Vault, plugin: &str, name: &str) -> Result<PluginSecretValue, ServeError> {
    const METHOD: &str = "pluginKernel.secretGet";
    check_plugin(METHOD, plugin)?;
    check_name(METHOD, name)?;
    if let Some(value) = vault.get(&service_of(plugin), name).map_err(|why| store_failed(METHOD, why))? {
        return Ok(PluginSecretValue { value: Some(value) });
    }
    let Some(old_id) = super::builtin_migration::legacy_secret_source(plugins_dir, plugin, name) else {
        return Ok(PluginSecretValue { value: None });
    };
    let legacy_known = {
        let _guard = lock();
        names_in(&read_index(home), old_id).iter().any(|known| known == name)
    };
    if !legacy_known {
        return Ok(PluginSecretValue { value: None });
    }
    let Some(legacy_val) = vault.get(&service_of(old_id), name).map_err(|why| store_failed(METHOD, why))? else {
        return Ok(PluginSecretValue { value: None });
    };
    if !legacy_val.is_empty() && legacy_val.chars().count() <= MAX_VALUE_LENGTH && set_in(home, vault, plugin, name, &legacy_val).is_ok() {
        let _ = super::builtin_migration::mark_secrets_migrated(plugins_dir, plugin, &[name.to_owned()]);
    }
    Ok(PluginSecretValue { value: Some(legacy_val) })
}

pub fn remove_migrated_in(home: &Path, plugins_dir: &Path, vault: &dyn Vault, plugin: &str, name: &str) -> Result<PluginSecretNames, ServeError> {
    let names = remove_in(home, vault, plugin, name)?;
    if super::builtin_migration::renamed_source(plugin).is_some() {
        let _ = super::builtin_migration::mark_secrets_migrated(plugins_dir, plugin, &[name.to_owned()]);
    }
    Ok(names)
}

pub fn clear_migrated_in(home: &Path, plugins_dir: &Path, vault: &dyn Vault, plugin: &str) -> Result<PluginSecretNames, ServeError> {
    if let Some(old_id) = super::builtin_migration::renamed_source(plugin) {
        let legacy = {
            let _guard = lock();
            names_in(&read_index(home), old_id)
        };
        let _ = super::builtin_migration::mark_secrets_migrated(plugins_dir, plugin, &legacy);
    }
    clear_in(home, vault, plugin)
}

pub fn set_in(home: &Path, vault: &dyn Vault, plugin: &str, name: &str, value: &str) -> Result<PluginSecretNames, ServeError> {
    const METHOD: &str = "pluginKernel.secretSet";
    check_plugin(METHOD, plugin)?;
    check_name(METHOD, name)?;
    if value.is_empty() || value.chars().count() > MAX_VALUE_LENGTH {
        return Err(ServeError::bad_params(METHOD, format!("value must be 1-{MAX_VALUE_LENGTH} characters")));
    }
    let _guard = lock();
    let index = read_index(home);
    let mut names = names_in(&index, plugin);
    if !names.iter().any(|known| known == name) {
        if names.len() >= MAX_NAMES {
            return Err(ServeError::new("too-many", format!("{METHOD}: a plugin keeps at most {MAX_NAMES} secrets")));
        }
        names.push(name.to_string());
        names.sort();
    }
    vault.set(&service_of(plugin), name, value).map_err(|why| store_failed(METHOD, why))?;
    write_index(METHOD, home, index, plugin, &names)?;
    Ok(PluginSecretNames { names })
}

pub fn remove_in(home: &Path, vault: &dyn Vault, plugin: &str, name: &str) -> Result<PluginSecretNames, ServeError> {
    const METHOD: &str = "pluginKernel.secretRemove";
    check_plugin(METHOD, plugin)?;
    check_name(METHOD, name)?;
    let _guard = lock();
    vault.delete(&service_of(plugin), name).map_err(|why| store_failed(METHOD, why))?;
    let index = read_index(home);
    let names: Vec<String> = names_in(&index, plugin).into_iter().filter(|known| known != name).collect();
    write_index(METHOD, home, index, plugin, &names)?;
    Ok(PluginSecretNames { names })
}

pub fn clear_in(home: &Path, vault: &dyn Vault, plugin: &str) -> Result<PluginSecretNames, ServeError> {
    const METHOD: &str = "pluginKernel.secretClear";
    check_plugin(METHOD, plugin)?;
    let _guard = lock();
    let index = read_index(home);
    let service = service_of(plugin);
    let mut kept = Vec::new();
    let mut failure = None;
    for name in names_in(&index, plugin) {
        if let Err(why) = vault.delete(&service, &name) {
            failure.get_or_insert(why);
            kept.push(name);
        }
    }
    write_index(METHOD, home, index, plugin, &kept)?;
    match failure {
        Some(why) => Err(store_failed(METHOD, why)),
        None => Ok(PluginSecretNames::default()),
    }
}

#[cfg(test)]
#[path = "secrets_tests.rs"]
mod tests;
