#[path = "builtin_migration_files.rs"]
mod files;
#[path = "builtin_migration_yml.rs"]
mod yml;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::builtins::{
    builtins_file,
    recovery::{self, SWITCHES_FILE},
    FILE as PLUGINS_YML,
};

pub use files::plugin_subdir;
use files::{copy_and_verify_data_tree, inspect_target_package, migrate_keybindings, verify_data_tree};
use yml::{ensure_target_in_yml, read_yml_info, scalar_config};

pub const STAGE_ENV_VAR: &str = "FUYU_BUILTIN_MIGRATION_STAGE";
pub const MIGRATION_STATE_FILE: &str = "builtin-migration.json";
pub const MIGRATION_STATE_VERSION: u32 = 1;
const DATA_DIR: &str = "data";
const RENAMED_JSON: &str =
    include_str!("../../../../../../../packages/plugin-base/src/app/renamed-builtins.json");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedSpec {
    pub old_id: String,
    pub target: String,
    pub stage: u8,
    pub required_services: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RenamedFile {
    format: u32,
    #[serde(default)]
    renamed: BTreeMap<String, RawRenamedSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRenamedSpec {
    target: String,
    #[serde(default = "default_stage")]
    stage: u8,
    #[serde(default)]
    required_services: Vec<String>,
}

fn default_stage() -> u8 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationState {
    pub version: u32,
    #[serde(default)]
    pub entries: BTreeMap<String, Map<String, Value>>,
}

impl Default for MigrationState {
    fn default() -> Self {
        Self {
            version: MIGRATION_STATE_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationSnapshot {
    pub superseded: BTreeMap<String, String>,
    pub retired: BTreeSet<String>,
    pub external_disabled: BTreeSet<String>,
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn parse_renamed_specs(text: &str) -> Vec<RenamedSpec> {
    let Ok(parsed) = serde_json::from_str::<RenamedFile>(text) else {
        return Vec::new();
    };
    if parsed.format != 1 {
        return Vec::new();
    }
    parsed
        .renamed
        .into_iter()
        .filter_map(|(old_id, item)| {
            let clean_old = old_id.trim().to_owned();
            let clean_target = item.target.trim().to_owned();
            if clean_old.is_empty() || clean_target.is_empty() {
                return None;
            }
            let stage = match item.stage {
                2 => 2,
                3 => 3,
                _ => 1,
            };
            let required_services = item
                .required_services
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            Some(RenamedSpec {
                old_id: clean_old,
                target: clean_target,
                stage,
                required_services,
            })
        })
        .collect()
}

pub fn renamed_specs() -> &'static [RenamedSpec] {
    static SPECS: OnceLock<Vec<RenamedSpec>> = OnceLock::new();
    SPECS.get_or_init(|| parse_renamed_specs(RENAMED_JSON))
}

pub fn renamed_target(old_id: &str) -> Option<&'static str> {
    renamed_specs()
        .iter()
        .find(|spec| spec.old_id == old_id)
        .map(|spec| spec.target.as_str())
}

pub fn renamed_source(target_id: &str) -> Option<&'static str> {
    renamed_specs()
        .iter()
        .find(|spec| spec.target == target_id)
        .map(|spec| spec.old_id.as_str())
}

fn parse_stage_overrides(env_override: Option<&str>) -> BTreeMap<String, u8> {
    let mut out = BTreeMap::new();
    let Some(raw) = env_override.map(str::trim).filter(|s| !s.is_empty()) else {
        return out;
    };
    for token in raw.split(',') {
        let trimmed = token.trim();
        if matches!(trimmed, "1" | "2" | "3") {
            if let Ok(stage) = trimmed.parse::<u8>() {
                out.insert("*".to_owned(), stage);
            }
            continue;
        }
        if let Some((id, val)) = trimmed.split_once('=') {
            let id = id.trim();
            let val = val.trim();
            if !id.is_empty() && matches!(val, "1" | "2" | "3") {
                if let Ok(stage) = val.parse::<u8>() {
                    out.insert(id.to_owned(), stage);
                }
            }
        }
    }
    out
}

pub fn effective_specs(env_override: Option<&str>) -> Vec<RenamedSpec> {
    let overrides = parse_stage_overrides(env_override);
    renamed_specs()
        .iter()
        .cloned()
        .map(|mut spec| {
            if let Some(&stage) = overrides.get(&spec.old_id).or_else(|| overrides.get("*")) {
                spec.stage = stage;
            }
            spec
        })
        .collect()
}

pub fn read_migration_state(plugins_dir: &Path) -> MigrationState {
    let file = plugins_dir.join(MIGRATION_STATE_FILE);
    let Ok(text) = fs::read_to_string(file) else {
        return MigrationState::default();
    };
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(&text) else {
        return MigrationState::default();
    };
    if root.get("version").and_then(Value::as_u64) != Some(u64::from(MIGRATION_STATE_VERSION)) {
        return MigrationState::default();
    }
    let Some(Value::Object(raw_entries)) = root.get("entries") else {
        return MigrationState::default();
    };
    let mut entries = BTreeMap::new();
    for (old_id, item) in raw_entries {
        if let Value::Object(obj) = item {
            if obj.get("target").and_then(Value::as_str).is_some() {
                entries.insert(old_id.clone(), obj.clone());
            }
        }
    }
    MigrationState {
        version: MIGRATION_STATE_VERSION,
        entries,
    }
}

pub fn write_migration_state(plugins_dir: &Path, state: &MigrationState) -> Result<(), String> {
    fs::create_dir_all(plugins_dir).map_err(|e| e.to_string())?;
    let payload = MigrationState {
        version: MIGRATION_STATE_VERSION,
        entries: state.entries.clone(),
    };
    let encoded = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fuyu_base::fs_write::replace_file(
        &plugins_dir.join(MIGRATION_STATE_FILE),
        format!("{encoded}\n").as_bytes(),
    )
    .map_err(|e| e.to_string())
}

fn build_snapshot(
    plugins_dir: &Path,
    specs: &[RenamedSpec],
    state: &MigrationState,
) -> MigrationSnapshot {
    let mut snapshot = MigrationSnapshot::default();
    let yml_file = plugins_dir.join(PLUGINS_YML);
    let disabled_ids = builtins_file::disabled_ids(&fs::read_to_string(&yml_file).unwrap_or_default());
    for spec in specs {
        let entry = state.entries.get(&spec.old_id);
        let active_owner = entry
            .and_then(|e| e.get("activeOwner"))
            .and_then(Value::as_str)
            .unwrap_or(&spec.old_id);
        let retired = entry
            .and_then(|e| e.get("builtinRetired"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if retired {
            snapshot.retired.insert(spec.old_id.clone());
        }
        if active_owner == spec.target {
            snapshot
                .superseded
                .insert(spec.old_id.clone(), spec.target.clone());
            let pkg = inspect_target_package(plugins_dir, &spec.target);
            let yml_info = read_yml_info(&yml_file, &spec.old_id, &spec.target);
            if disabled_ids.contains(&spec.target)
                || yml_info.is_target_disabled(&spec.target)
                || !pkg.installed
                || !pkg.valid
            {
                snapshot.external_disabled.insert(spec.target.clone());
            }
        }
    }
    snapshot
}

impl yml::YmlMigrationInfo {
    fn is_target_disabled(&self, target_id: &str) -> bool {
        self.target.disabled || self.disabled_ids.contains(target_id)
    }
}

pub fn snapshot_with_specs(plugins_dir: &Path, specs: &[RenamedSpec]) -> MigrationSnapshot {
    let state = read_migration_state(plugins_dir);
    build_snapshot(plugins_dir, specs, &state)
}

pub fn snapshot_in(plugins_dir: &Path, env_override: Option<&str>) -> MigrationSnapshot {
    let specs = effective_specs(env_override);
    snapshot_with_specs(plugins_dir, &specs)
}

pub fn prepare_before_host(
    plugins_dir: &Path,
    env_override: Option<&str>,
    now_ms: u64,
) -> MigrationSnapshot {
    let specs = effective_specs(env_override);
    prepare_before_host_with_specs(plugins_dir, &specs, now_ms)
}

pub fn prepare_before_host_with_specs(
    plugins_dir: &Path,
    specs: &[RenamedSpec],
    now_ms: u64,
) -> MigrationSnapshot {
    if specs.is_empty() {
        return MigrationSnapshot::default();
    }
    let yml_file = plugins_dir.join(PLUGINS_YML);
    let data_root = plugins_dir.join(DATA_DIR);
    let known = recovery::load(&plugins_dir.join(SWITCHES_FILE));
    let mut state = read_migration_state(plugins_dir);
    let mut dirty = false;

    for spec in specs {
        let prev = state.entries.get(&spec.old_id).cloned().unwrap_or_default();
        let yml_info = read_yml_info(&yml_file, &spec.old_id, &spec.target);
        let was_enabled = if yml_info.old_present {
            !yml_info.old_disabled
        } else {
            prev.get("builtinWasEnabled")
                .and_then(Value::as_bool)
                .or_else(|| known.get(&spec.old_id).map(|sw| sw.enabled))
                .unwrap_or(true)
        };
        let old_config = if !yml_info.old_config.is_empty() {
            yml_info.old_config.clone()
        } else {
            scalar_config(prev.get("builtinConfig"))
                .into_iter()
                .chain(
                    known
                        .get(&spec.old_id)
                        .map(|sw| sw.config.clone())
                        .unwrap_or_default(),
                )
                .collect()
        };
        let pkg = inspect_target_package(plugins_dir, &spec.target);
        let mut next = prev.clone();
        next.insert("target".to_owned(), Value::String(spec.target.clone()));
        next.insert("stage".to_owned(), Value::from(spec.stage));
        next.insert("builtinWasEnabled".to_owned(), Value::Bool(was_enabled));
        next.insert("builtinConfig".to_owned(), Value::Object(old_config.clone()));
        next.insert("updatedAt".to_owned(), Value::from(now_ms));

        if spec.stage == 1 {
            let data_ok = plugin_subdir(&data_root, &spec.old_id)
                .and_then(|d| verify_data_tree(&d))
                .is_ok();
            let phase = if !data_ok {
                "stage1-invalid"
            } else if pkg.installed && pkg.valid {
                "stage1-verified"
            } else {
                "stage1-pending"
            };
            next.insert("phase".to_owned(), Value::String(phase.to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            next.insert("dataVerified".to_owned(), Value::Bool(data_ok));
            next.insert(
                "installedVersion".to_owned(),
                pkg.version.map_or(Value::Null, Value::String),
            );
            next.insert("rollback".to_owned(), Value::Null);
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        if !yml_info.intact {
            next.insert("phase".to_owned(), Value::String("config-corrupt".to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        if !pkg.installed {
            let retired = spec.stage == 3;
            next.insert(
                "phase".to_owned(),
                Value::String(
                    if retired {
                        "stage3-uninstalled"
                    } else {
                        "waiting-package"
                    }
                    .to_owned(),
                ),
            );
            next.insert(
                "activeOwner".to_owned(),
                Value::String(if retired { &spec.target } else { &spec.old_id }.clone()),
            );
            next.insert("builtinRetired".to_owned(), Value::Bool(retired));
            next.insert("installedVersion".to_owned(), Value::Null);
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        if !pkg.valid {
            let reason = pkg
                .reason
                .unwrap_or_else(|| format!("invalid package {}", spec.target));
            let ver = pkg.version.clone().unwrap_or_else(|| "unknown".to_owned());
            next.insert("phase".to_owned(), Value::String("rolled-back".to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            next.insert(
                "installedVersion".to_owned(),
                pkg.version.map_or(Value::Null, Value::String),
            );
            next.insert(
                "rollback".to_owned(),
                json!({ "reason": reason, "packageVersion": ver, "at": now_ms }),
            );
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        if !yml_info.target.trusted() {
            next.insert("phase".to_owned(), Value::String("untrusted-target".to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            next.insert(
                "installedVersion".to_owned(),
                pkg.version.map_or(Value::Null, Value::String),
            );
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        let rolled_back_same_ver = spec.stage == 2
            && prev.get("phase").and_then(Value::as_str) == Some("rolled-back")
            && prev
                .get("rollback")
                .and_then(Value::as_object)
                .and_then(|r| r.get("packageVersion"))
                .and_then(Value::as_str)
                .is_some_and(|rv| Some(rv) == pkg.version.as_deref());
        if rolled_back_same_ver {
            next.insert("phase".to_owned(), Value::String("rolled-back".to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        if let Err(why) = copy_and_verify_data_tree(&data_root, &spec.old_id, &spec.target, &old_config) {
            let ver = pkg.version.clone().unwrap_or_else(|| "unknown".to_owned());
            next.insert("phase".to_owned(), Value::String("rolled-back".to_owned()));
            next.insert("activeOwner".to_owned(), Value::String(spec.old_id.clone()));
            next.insert("builtinRetired".to_owned(), Value::Bool(false));
            next.insert(
                "rollback".to_owned(),
                json!({ "reason": why, "packageVersion": ver, "at": now_ms }),
            );
            state.entries.insert(spec.old_id.clone(), next);
            dirty = true;
            continue;
        }

        let prev_rewritten = prev.get("ymlRewritten").and_then(Value::as_bool) == Some(true);
        let inherit_disabled = !prev_rewritten && !was_enabled;
        let _ = ensure_target_in_yml(&yml_file, &yml_info, &spec.target, inherit_disabled);
        let shortcuts_migrated = migrate_keybindings(plugins_dir, &spec.old_id, &spec.target)
            || prev.get("shortcutsMigrated").and_then(Value::as_bool) == Some(true);
        let already_healthy = matches!(
            prev.get("phase").and_then(Value::as_str),
            Some("stage2-active" | "stage3-retired")
        ) && prev.get("installedVersion").and_then(Value::as_str)
            == pkg.version.as_deref();

        let phase = if spec.stage == 3 {
            "stage3-retired"
        } else if already_healthy {
            "stage2-active"
        } else {
            "stage2-starting"
        };
        next.insert("phase".to_owned(), Value::String(phase.to_owned()));
        next.insert("activeOwner".to_owned(), Value::String(spec.target.clone()));
        next.insert("builtinRetired".to_owned(), Value::Bool(spec.stage == 3));
        next.insert("dataCopied".to_owned(), Value::Bool(true));
        next.insert("dataVerified".to_owned(), Value::Bool(true));
        next.insert("ymlRewritten".to_owned(), Value::Bool(true));
        next.insert("shortcutsMigrated".to_owned(), Value::Bool(shortcuts_migrated));
        next.insert(
            "installedVersion".to_owned(),
            pkg.version.map_or(Value::Null, Value::String),
        );
        next.insert("rollback".to_owned(), Value::Null);
        state.entries.insert(spec.old_id.clone(), next);
        dirty = true;
    }

    if dirty {
        let _ = write_migration_state(plugins_dir, &state);
    }
    build_snapshot(plugins_dir, specs, &state)
}

#[cfg(test)]
#[path = "builtin_migration_tests.rs"]
mod tests;
