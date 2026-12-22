use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
};

use serde::{Deserialize, Serialize};

use crate::agent_status::{env::windows_home_dir, hook_turn, may_change_hook_files, per_agent_hooks, statusline_origin::same_file};
use fuyu_base::user_error::UserError;

pub const FILE_NAME: &str = "agent-config-dirs.json";
const SETTINGS_WINDOW_LABEL: &str = "settings";
const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct ProviderSpec {
    pub id: &'static str,
    pub env_vars: &'static [&'static str],
    pub default_rel: &'static [&'static str],
    pub extra_rel: &'static [&'static [&'static str]],
    pub xdg_config: bool,
}

pub const PROVIDERS: &[ProviderSpec] = &[
    ProviderSpec { id: "claudeCode", env_vars: &["CLAUDE_CONFIG_DIR"], default_rel: &[".claude"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "codex", env_vars: &["CODEX_HOME"], default_rel: &[".codex"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "antigravity", env_vars: &[], default_rel: &[".gemini"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "cursor", env_vars: &[], default_rel: &[".cursor"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "opencode", env_vars: &["XDG_CONFIG_HOME"], default_rel: &[".config", "opencode"], extra_rel: &[&[".local", "share", "opencode"]], xdg_config: true },
    ProviderSpec { id: "workbuddy", env_vars: &["WORKBUDDY_CONFIG_DIR"], default_rel: &[".workbuddy"], extra_rel: &[&[".workbuddy-ai"]], xdg_config: false },
    ProviderSpec { id: "dsh", env_vars: &["DSH_HOME", "DSH_DESKTOP_NEXT_HOME"], default_rel: &[".dsh"], extra_rel: &[&[".dsh-beta"]], xdg_config: false },
    ProviderSpec { id: "kimiCode", env_vars: &["KIMI_CODE_HOME"], default_rel: &[".kimi-code"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "copilot", env_vars: &["COPILOT_HOME"], default_rel: &[".copilot"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "droid", env_vars: &["FACTORY_HOME"], default_rel: &[".factory"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "pi", env_vars: &["PI_CODING_AGENT_DIR"], default_rel: &[".pi", "agent"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "hermes", env_vars: &["HERMES_HOME"], default_rel: &[".hermes"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "qoder", env_vars: &["QODER_CONFIG_DIR", "QODERCN_CONFIG_DIR"], default_rel: &[".qoder"], extra_rel: &[&[".qoder-cn"]], xdg_config: false },
    ProviderSpec { id: "codebuddy", env_vars: &["CODEBUDDY_CONFIG_DIR"], default_rel: &[".codebuddy"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "qwen", env_vars: &["QWEN_HOME"], default_rel: &[".qwen"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "trae", env_vars: &[], default_rel: &[".trae"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "traeCn", env_vars: &[], default_rel: &[".trae-cn"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "zcode", env_vars: &["ZCODE_DB_PATH"], default_rel: &[".zcode"], extra_rel: &[], xdg_config: false },
    ProviderSpec { id: "mimo", env_vars: &["MIMOCODE_HOME", "XDG_CONFIG_HOME"], default_rel: &[".config", "mimocode"], extra_rel: &[&[".local", "share", "mimocode"]], xdg_config: true },
    ProviderSpec { id: "grok", env_vars: &["GROK_HOME"], default_rel: &[".grok"], extra_rel: &[], xdg_config: false },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfigDirSource {
    Override,
    Env,
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfigDirEntry {
    pub provider: &'static str,
    pub override_path: Option<String>,
    pub effective_path: String,
    pub default_path: String,
    pub env_var: Option<&'static str>,
    pub source: ConfigDirSource,
    pub exists: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedConfigDirs {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    overrides: BTreeMap<String, String>,
}

fn default_version() -> u32 {
    FORMAT_VERSION
}

#[derive(Default)]
struct Store {
    loaded: bool,
    overrides: BTreeMap<String, PathBuf>,
}

static STORE: RwLock<Store> = RwLock::new(Store {
    loaded: false,
    overrides: BTreeMap::new(),
});

pub fn spec_for(provider: &str) -> Option<&'static ProviderSpec> {
    PROVIDERS.iter().find(|spec| spec.id == provider)
}

fn join_rel(base: &Path, rel: &[&str]) -> PathBuf {
    rel.iter().fold(base.to_path_buf(), |path, part| path.join(part))
}

pub fn expand_user_path(raw: &str, home_dir: &Path) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let expanded = if trimmed == "~" {
        home_dir.to_path_buf()
    } else if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        home_dir.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    expanded.is_absolute().then_some(expanded)
}

fn read_persisted_file(path: &Path, home_dir: Option<&Path>) -> BTreeMap<String, PathBuf> {
    let Ok(meta) = fs::metadata(path) else {
        return BTreeMap::new();
    };
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return BTreeMap::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<PersistedConfigDirs>(&text) else {
        return BTreeMap::new();
    };
    let mut map = BTreeMap::new();
    for (provider, raw) in parsed.overrides {
        if spec_for(&provider).is_none() {
            continue;
        }
        let path = match home_dir {
            Some(home) => expand_user_path(&raw, home),
            None => {
                let trimmed = raw.trim();
                let candidate = PathBuf::from(trimmed);
                (!trimmed.is_empty() && !trimmed.contains('\0') && candidate.is_absolute()).then_some(candidate)
            }
        };
        if let Some(valid) = path {
            map.insert(provider, valid);
        }
    }
    map
}

fn ensure_loaded() {
    {
        let guard = STORE.read().unwrap_or_else(PoisonError::into_inner);
        if guard.loaded {
            return;
        }
    }
    let mut guard = STORE.write().unwrap_or_else(PoisonError::into_inner);
    if guard.loaded {
        return;
    }
    if let Some(fuyu_home) = fuyu_base::home_dir::current() {
        let home_dir = windows_home_dir().ok();
        guard.overrides = read_persisted_file(&fuyu_home.join(FILE_NAME), home_dir.as_deref());
    }
    guard.loaded = true;
}

#[cfg(not(test))]
pub fn process_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

#[cfg(test)]
pub fn process_env(_name: &str) -> Option<OsString> {
    None
}

pub fn override_for(provider: &str) -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(found) = TEST_OVERRIDES.with(|cell| cell.borrow().as_ref().map(|map| map.get(provider).cloned())) {
        return found;
    }
    ensure_loaded();
    let guard = STORE.read().unwrap_or_else(PoisonError::into_inner);
    guard.overrides.get(provider).cloned()
}

fn save_to_disk(fuyu_home: &Path, overrides: &BTreeMap<String, PathBuf>) -> Result<(), UserError> {
    let persisted = PersistedConfigDirs {
        version: FORMAT_VERSION,
        overrides: overrides.iter().map(|(k, v)| (k.clone(), v.to_string_lossy().into_owned())).collect(),
    };
    let json = serde_json::to_string_pretty(&persisted)
        .map_err(|error| UserError::new("agentConfigDirs.save", "Could not save Agent config folders.").detail(error))?;
    super::write_private_text_file(&fuyu_home.join(FILE_NAME), &json)
        .map_err(|error| UserError::new("agentConfigDirs.save", "Could not save Agent config folders.").detail(error))
}

fn env_dir_for(spec: &ProviderSpec, env: &impl Fn(&str) -> Option<OsString>) -> Option<(&'static str, PathBuf)> {
    for &var in spec.env_vars {
        let Some(raw) = env(var) else {
            continue;
        };
        let text = raw.to_string_lossy();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first = if var == "CLAUDE_CONFIG_DIR" {
            trimmed.split(',').map(str::trim).find(|part| !part.is_empty()).unwrap_or(trimmed)
        } else {
            trimmed
        };
        let mut path = PathBuf::from(first);
        if !path.is_absolute() {
            continue;
        }
        if var == "XDG_CONFIG_HOME" && spec.xdg_config {
            let app = if spec.id == "mimo" { "mimocode" } else { spec.id };
            path = path.join(app);
        } else if var == "MIMOCODE_HOME" {
            path = path.join("config");
        } else if var == "ZCODE_DB_PATH" {
            if let Some(parent) = path.parent() {
                path = parent.to_path_buf();
            }
        }
        return Some((var, path));
    }
    None
}

pub fn resolve_entries(
    home_dir: &Path,
    overrides: &BTreeMap<String, PathBuf>,
    env: &impl Fn(&str) -> Option<OsString>,
) -> Vec<AgentConfigDirEntry> {
    PROVIDERS
        .iter()
        .map(|spec| {
            let default_path = join_rel(home_dir, spec.default_rel);
            let override_dir = overrides.get(spec.id).cloned();
            let env_hit = env_dir_for(spec, env);
            let (effective, source, env_var) = if let Some(dir) = &override_dir {
                (dir.clone(), ConfigDirSource::Override, env_hit.as_ref().map(|(var, _)| *var).or_else(|| spec.env_vars.first().copied()))
            } else if let Some((var, dir)) = env_hit {
                (dir, ConfigDirSource::Env, Some(var))
            } else {
                let found_extra = spec.extra_rel.iter().map(|rel| join_rel(home_dir, rel)).find(|dir| dir.is_dir());
                let chosen = if default_path.is_dir() {
                    default_path.clone()
                } else {
                    found_extra.unwrap_or_else(|| default_path.clone())
                };
                (chosen, ConfigDirSource::Default, spec.env_vars.first().copied())
            };
            let exists = effective.is_dir();
            AgentConfigDirEntry {
                provider: spec.id,
                override_path: override_dir.map(|dir| dir.to_string_lossy().into_owned()),
                effective_path: effective.to_string_lossy().into_owned(),
                default_path: default_path.to_string_lossy().into_owned(),
                env_var,
                source,
                exists,
            }
        })
        .collect()
}

pub fn require_settings_window(label: &str) -> Result<(), UserError> {
    if label == SETTINGS_WINDOW_LABEL {
        Ok(())
    } else {
        Err(UserError::new("internal", "Only the settings window can change Agent config folders.").detail(format!("window={label}")))
    }
}

pub fn validate_override(provider: &str, raw: Option<&str>, home_dir: &Path) -> Result<Option<PathBuf>, UserError> {
    if spec_for(provider).is_none() {
        return Err(UserError::new("agentConfigDirs.unknownProvider", "Unknown AI Agent.").arg("provider", provider));
    }
    let Some(text) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let expanded = expand_user_path(text, home_dir)
        .ok_or_else(|| UserError::new("agentConfigDirs.notAbsolute", "Enter a full folder path."))?;
    if expanded.exists() && !expanded.is_dir() {
        return Err(UserError::new("agentConfigDirs.notDirectory", "This path points to a file, not a folder.")
            .arg("path", expanded.display().to_string()));
    }
    Ok(Some(expanded))
}

fn invalidate_scan_caches() {
    super::session_scan::clear_cache();
    super::session_files::clear_cache();
    super::claude_compat::clear_cache();
}

pub fn get_in(fuyu_home: Option<&Path>) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    let home_dir = windows_home_dir().map_err(|error| UserError::new("internal", "Could not locate your home folder.").detail(error))?;
    let mut guard = STORE.write().unwrap_or_else(PoisonError::into_inner);
    if !guard.loaded {
        let dir: Option<&Path> = match fuyu_home {
            Some(dir) => Some(dir),
            None => fuyu_base::home_dir::current(),
        };
        if let Some(dir) = dir {
            guard.overrides = read_persisted_file(&dir.join(FILE_NAME), Some(&home_dir));
        }
        guard.loaded = true;
    }
    let overrides = guard.overrides.clone();
    drop(guard);
    Ok(resolve_entries(&home_dir, &overrides, &process_env))
}

pub fn clear_left_folders(
    agent_home: &Path,
    home_dir: &Path,
    before: &[AgentConfigDirEntry],
    after: &[AgentConfigDirEntry],
) -> Result<(), UserError> {
    let mut left = Vec::new();
    let mut errors = Vec::new();
    let moved = before.iter().zip(after).filter(|(old, new)| !same_file(Path::new(&old.effective_path), Path::new(&new.effective_path)));
    for (old, new) in moved.filter(|(old, _)| per_agent_hooks::has_hooks(old.provider)) {
        if let Err(error) = per_agent_hooks::leave_folder(agent_home, home_dir, old.provider, Path::new(&new.effective_path)) {
            left.push(old.effective_path.clone());
            errors.push(format!("{}: {error}", old.provider));
        }
    }
    if errors.is_empty() {
        return Ok(());
    }
    Err(UserError::new("agentConfigDirs.oldHooks", "The folder was changed, but Fuyu's hooks could not be cleared from the old one.")
        .arg("path", left.join(", "))
        .detail(errors.join("; ")))
}

fn change_in(
    window_label: &str,
    fuyu_home: &Path,
    agent_home: &Path,
    change: impl FnOnce(&mut BTreeMap<String, PathBuf>, &Path) -> Result<(), UserError>,
) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    require_settings_window(window_label)?;
    let home_dir = windows_home_dir().map_err(|error| UserError::new("internal", "Could not locate your home folder.").detail(error))?;
    let _turn = hook_turn::take(&home_dir)
        .map_err(|error| UserError::new("agentConfigDirs.busy", "Fuyu is still changing the agents' hooks.").detail(error))?;
    let current = {
        let mut guard = STORE.write().unwrap_or_else(PoisonError::into_inner);
        if !guard.loaded {
            guard.overrides = read_persisted_file(&fuyu_home.join(FILE_NAME), Some(&home_dir));
            guard.loaded = true;
        }
        guard.overrides.clone()
    };
    let mut next = current.clone();
    change(&mut next, &home_dir)?;
    let before = resolve_entries(&home_dir, &current, &process_env);
    let after = resolve_entries(&home_dir, &next, &process_env);
    save_to_disk(fuyu_home, &next)?;
    let cleared = if may_change_hook_files() { clear_left_folders(agent_home, &home_dir, &before, &after) } else { Ok(()) };
    STORE.write().unwrap_or_else(PoisonError::into_inner).overrides = next;
    invalidate_scan_caches();
    cleared.map(|()| after)
}

pub fn set_in(
    window_label: &str,
    fuyu_home: &Path,
    agent_home: &Path,
    provider: String,
    path: Option<String>,
) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    change_in(window_label, fuyu_home, agent_home, |overrides, home_dir| {
        match validate_override(&provider, path.as_deref(), home_dir)? {
            Some(dir) => overrides.insert(provider, dir),
            None => overrides.remove(&provider),
        };
        Ok(())
    })
}

pub fn reset_in(window_label: &str, fuyu_home: &Path, agent_home: &Path) -> Result<Vec<AgentConfigDirEntry>, UserError> {
    change_in(window_label, fuyu_home, agent_home, |overrides, _| {
        overrides.clear();
        Ok(())
    })
}

#[cfg(test)]
thread_local! {
    static TEST_OVERRIDES: std::cell::RefCell<Option<BTreeMap<String, PathBuf>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub fn with_test_overrides<T>(pairs: &[(&str, &Path)], run: impl FnOnce() -> T) -> T {
    let mut map = BTreeMap::new();
    for (provider, path) in pairs {
        map.insert((*provider).to_owned(), path.to_path_buf());
    }
    let previous = TEST_OVERRIDES.with(|cell| cell.borrow_mut().replace(map));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
    TEST_OVERRIDES.with(|cell| {
        *cell.borrow_mut() = previous;
    });
    match result {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

#[cfg(test)]
#[path = "config_dirs_tests.rs"]
mod tests;
