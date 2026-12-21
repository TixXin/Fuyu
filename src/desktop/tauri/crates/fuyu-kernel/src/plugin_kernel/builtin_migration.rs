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
use files::{
    copy_and_verify_data_tree, data_fingerprint, inspect_target_package, migrate_keybindings,
    verify_data_tree,
};
use yml::{read_yml_info, scalar_config, set_entry_disabled};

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
    #[serde(skip)]
    pub corrupt: Option<String>,
}

impl Default for MigrationState {
    fn default() -> Self {
        Self {
            version: MIGRATION_STATE_VERSION,
            entries: BTreeMap::new(),
            corrupt: None,
        }
    }
}

impl MigrationState {
    fn unreadable(why: impl Into<String>) -> Self {
        Self {
            corrupt: Some(why.into()),
            ..Self::default()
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
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return MigrationState::default(),
        Err(err) => return MigrationState::unreadable(err.to_string()),
    };
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(&text) else {
        return MigrationState::unreadable("invalid JSON");
    };
    if root.get("version").and_then(Value::as_u64) != Some(u64::from(MIGRATION_STATE_VERSION)) {
        return MigrationState::unreadable("unknown state format");
    }
    let Some(Value::Object(raw_entries)) = root.get("entries") else {
        return MigrationState::unreadable("unknown state format");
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
        corrupt: None,
    }
}

pub fn write_migration_state(plugins_dir: &Path, state: &MigrationState) -> Result<(), String> {
    fs::create_dir_all(plugins_dir).map_err(|e| e.to_string())?;
    let payload = MigrationState {
        version: MIGRATION_STATE_VERSION,
        entries: state.entries.clone(),
        corrupt: None,
    };
    let encoded = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    fuyu_base::fs_write::replace_file(
        &plugins_dir.join(MIGRATION_STATE_FILE),
        format!("{encoded}\n").as_bytes(),
    )
    .map_err(|e| e.to_string())
}

fn text_of<'a>(entry: Option<&'a Map<String, Value>>, key: &str) -> Option<&'a str> {
    entry.and_then(|e| e.get(key)).and_then(Value::as_str)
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
        if text_of(entry, "activeOwner") != Some(spec.target.as_str()) {
            continue;
        }
        let yml_info = read_yml_info(&yml_file, &spec.old_id, &spec.target);
        let owns = yml_info.target.trust(&spec.target).is_ok()
            || (text_of(entry, "phase") == Some("stage3-uninstalled") && !yml_info.target.present);
        if !owns {
            continue;
        }
        if entry.and_then(|e| e.get("builtinRetired")).and_then(Value::as_bool) == Some(true) {
            snapshot.retired.insert(spec.old_id.clone());
        }
        snapshot
            .superseded
            .insert(spec.old_id.clone(), spec.target.clone());
        let pkg = inspect_target_package(plugins_dir, &spec.target);
        if disabled_ids.contains(&spec.target)
            || yml_info.target.disabled
            || yml_info.disabled_ids.contains(&spec.target)
            || !pkg.installed
            || !pkg.valid
        {
            snapshot.external_disabled.insert(spec.target.clone());
        }
    }
    snapshot
}

pub fn snapshot_with_specs(plugins_dir: &Path, specs: &[RenamedSpec]) -> MigrationSnapshot {
    let state = read_migration_state(plugins_dir);
    build_snapshot(plugins_dir, specs, &state)
}

pub fn snapshot_in(plugins_dir: &Path, env_override: Option<&str>) -> MigrationSnapshot {
    let specs = effective_specs(env_override);
    snapshot_with_specs(plugins_dir, &specs)
}

pub fn legacy_secret_source(plugins_dir: &Path, target: &str, name: &str) -> Option<&'static str> {
    let old_id = renamed_source(target)?;
    let state = read_migration_state(plugins_dir);
    let entry = state.entries.get(old_id)?;
    if text_of(Some(entry), "activeOwner") != Some(target) {
        return None;
    }
    let yml_info = read_yml_info(&plugins_dir.join(PLUGINS_YML), old_id, target);
    yml_info.target.trust(target).ok()?;
    let done = entry
        .get("secretsMigrated")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(name)));
    (!done).then_some(old_id)
}

pub fn mark_secrets_migrated(plugins_dir: &Path, target: &str, names: &[String]) -> Result<(), String> {
    let Some(old_id) = renamed_source(target) else {
        return Ok(());
    };
    let mut state = read_migration_state(plugins_dir);
    if let Some(why) = state.corrupt.take() {
        return Err(why);
    }
    let Some(entry) = state.entries.get_mut(old_id) else {
        return Ok(());
    };
    let mut list: BTreeSet<String> = entry
        .get("secretsMigrated")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let before = list.len();
    list.extend(names.iter().cloned());
    if list.len() == before {
        return Ok(());
    }
    entry.insert("secretsMigrated".to_owned(), json!(list));
    write_migration_state(plugins_dir, &state)
}

pub fn prepare_before_host(
    plugins_dir: &Path,
    env_override: Option<&str>,
    now_ms: u64,
) -> MigrationSnapshot {
    let specs = effective_specs(env_override);
    prepare_before_host_with_specs(plugins_dir, &specs, now_ms)
}

struct Prepare<'a> {
    plugins_dir: &'a Path,
    yml_file: std::path::PathBuf,
    data_root: std::path::PathBuf,
    known: recovery::Switches,
    now_ms: u64,
}

fn put(next: &mut Map<String, Value>, key: &str, value: Value) {
    next.insert(key.to_owned(), value);
}

fn builtin_owned(next: &mut Map<String, Value>, spec: &RenamedSpec, phase: &str) {
    put(next, "phase", Value::String(phase.to_owned()));
    put(next, "activeOwner", Value::String(spec.old_id.clone()));
    put(next, "builtinRetired", Value::Bool(false));
    put(next, "dataAuthority", Value::String(spec.old_id.clone()));
    put(next, "validationError", Value::Null);
}

fn rollback_record(reason: String, version: Option<&str>, now_ms: u64) -> Value {
    json!({ "reason": reason, "packageVersion": version.unwrap_or("unknown"), "at": now_ms })
}

fn same_entry(prev: &Map<String, Value>, next: &Map<String, Value>) -> bool {
    let strip = |map: &Map<String, Value>| {
        let mut out = map.clone();
        out.remove("updatedAt");
        out
    };
    !prev.is_empty() && strip(prev) == strip(next)
}

fn stage1_data_check(ctx: &Prepare<'_>, spec: &RenamedSpec, prev: &Map<String, Value>) -> Option<String> {
    let dir = plugin_subdir(&ctx.data_root, &spec.old_id).ok()?;
    let print = data_fingerprint(&dir).ok()?;
    let unchanged = prev.get("dataVerified").and_then(Value::as_bool) == Some(true)
        && text_of(Some(prev), "dataFingerprint") == Some(print.as_str());
    (unchanged || verify_data_tree(&dir).is_ok()).then_some(print)
}

fn prepare_one(
    ctx: &Prepare<'_>,
    spec: &RenamedSpec,
    prev: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let yml_info = read_yml_info(&ctx.yml_file, &spec.old_id, &spec.target);
    let known = ctx.known.get(&spec.old_id);
    let was_enabled = if yml_info.old_present {
        !yml_info.old_disabled
    } else {
        prev.get("builtinWasEnabled")
            .and_then(Value::as_bool)
            .or_else(|| known.map(|sw| sw.enabled))
            .unwrap_or(true)
    };
    let old_config = if yml_info.old_config.is_empty() {
        scalar_config(prev.get("builtinConfig"))
            .into_iter()
            .chain(known.map(|sw| sw.config.clone()).unwrap_or_default())
            .collect()
    } else {
        yml_info.old_config.clone()
    };
    let pkg = inspect_target_package(ctx.plugins_dir, &spec.target);
    let version = pkg.version.clone().map_or(Value::Null, Value::String);
    let mut next = prev.clone();
    put(&mut next, "target", Value::String(spec.target.clone()));
    put(&mut next, "stage", Value::from(spec.stage));
    put(&mut next, "builtinWasEnabled", Value::Bool(was_enabled));
    put(&mut next, "builtinConfig", Value::Object(old_config.clone()));
    put(&mut next, "installedVersion", version);
    let was_target = text_of(Some(prev), "activeOwner") == Some(spec.target.as_str());
    let leave = |mut next: Map<String, Value>| {
        if was_target && yml_info.intact && yml_info.target.present {
            let moved = set_entry_disabled(&ctx.yml_file, &spec.old_id, yml_info.target.disabled);
            put(&mut next, "switchMoveError", moved.err().map_or(Value::Null, Value::String));
        }
        next
    };

    if spec.stage == 1 {
        let print = stage1_data_check(ctx, spec, prev);
        let phase = if print.is_none() || !yml_info.intact {
            "stage1-invalid"
        } else if pkg.installed && pkg.valid {
            "stage1-verified"
        } else {
            "stage1-pending"
        };
        builtin_owned(&mut next, spec, phase);
        put(&mut next, "dataVerified", Value::Bool(print.is_some()));
        put(&mut next, "dataFingerprint", print.map_or(Value::Null, Value::String));
        put(&mut next, "rollback", Value::Null);
        return Ok(leave(next));
    }
    if !yml_info.intact {
        builtin_owned(&mut next, spec, "config-corrupt");
        return Ok(next);
    }
    if !pkg.installed {
        put(&mut next, "installedVersion", Value::Null);
        if spec.stage == 3 {
            put(&mut next, "phase", Value::String("stage3-uninstalled".to_owned()));
            put(&mut next, "activeOwner", Value::String(spec.target.clone()));
            put(&mut next, "builtinRetired", Value::Bool(true));
            return Ok(next);
        }
        builtin_owned(&mut next, spec, "waiting-package");
        return Ok(leave(next));
    }
    if !pkg.valid {
        let reason = pkg.reason.clone().unwrap_or_else(|| format!("invalid package {}", spec.target));
        builtin_owned(&mut next, spec, "rolled-back");
        put(&mut next, "rollback", rollback_record(reason, pkg.version.as_deref(), ctx.now_ms));
        return Ok(leave(next));
    }
    if let Err(why) = yml_info.target.trust(&spec.target) {
        builtin_owned(&mut next, spec, "untrusted-target");
        put(&mut next, "validationError", Value::String(why));
        return Ok(leave(next));
    }
    let rolled_back_same_ver = spec.stage == 2
        && text_of(Some(prev), "phase") == Some("rolled-back")
        && prev
            .get("rollback")
            .and_then(|r| r.get("packageVersion"))
            .and_then(Value::as_str)
            .is_some_and(|rv| Some(rv) == pkg.version.as_deref());
    if rolled_back_same_ver {
        builtin_owned(&mut next, spec, "rolled-back");
        return Ok(leave(next));
    }
    if let Err(why) = copy_and_verify_data_tree(&ctx.data_root, &spec.old_id, &spec.target, &old_config) {
        builtin_owned(&mut next, spec, "rolled-back");
        put(&mut next, "rollback", rollback_record(why, pkg.version.as_deref(), ctx.now_ms));
        return Ok(leave(next));
    }
    if !was_target {
        set_entry_disabled(&ctx.yml_file, &spec.target, !was_enabled)?;
    }
    let shortcuts_migrated = migrate_keybindings(ctx.plugins_dir, &spec.old_id, &spec.target)
        || prev.get("shortcutsMigrated").and_then(Value::as_bool) == Some(true);
    let already_healthy = matches!(text_of(Some(prev), "phase"), Some("stage2-active" | "stage3-retired"))
        && text_of(Some(prev), "installedVersion") == pkg.version.as_deref();
    let phase = if spec.stage == 3 {
        "stage3-retired"
    } else if already_healthy {
        "stage2-active"
    } else {
        "stage2-starting"
    };
    put(&mut next, "phase", Value::String(phase.to_owned()));
    put(&mut next, "activeOwner", Value::String(spec.target.clone()));
    put(&mut next, "builtinRetired", Value::Bool(spec.stage == 3));
    put(&mut next, "dataCopied", Value::Bool(true));
    put(&mut next, "dataVerified", Value::Bool(true));
    put(&mut next, "dataAuthority", Value::String(spec.target.clone()));
    put(&mut next, "validationError", Value::Null);
    put(&mut next, "shortcutsMigrated", Value::Bool(shortcuts_migrated));
    put(&mut next, "rollback", Value::Null);
    Ok(next)
}

pub fn prepare_before_host_with_specs(
    plugins_dir: &Path,
    specs: &[RenamedSpec],
    now_ms: u64,
) -> MigrationSnapshot {
    if specs.is_empty() {
        return MigrationSnapshot::default();
    }
    let mut state = read_migration_state(plugins_dir);
    if state.corrupt.is_some() {
        return MigrationSnapshot::default();
    }
    let ctx = Prepare {
        plugins_dir,
        yml_file: plugins_dir.join(PLUGINS_YML),
        data_root: plugins_dir.join(DATA_DIR),
        known: recovery::load(&plugins_dir.join(SWITCHES_FILE)),
        now_ms,
    };
    let mut dirty = false;
    for spec in specs {
        let prev = state.entries.get(&spec.old_id).cloned().unwrap_or_default();
        let mut next = prepare_one(&ctx, spec, &prev).unwrap_or_else(|why| {
            let mut failed = prev.clone();
            put(&mut failed, "target", Value::String(spec.target.clone()));
            put(&mut failed, "stage", Value::from(spec.stage));
            builtin_owned(&mut failed, spec, "prepare-failed");
            put(&mut failed, "validationError", Value::String(why));
            failed
        });
        if same_entry(&prev, &next) {
            continue;
        }
        put(&mut next, "updatedAt", Value::from(now_ms));
        state.entries.insert(spec.old_id.clone(), next);
        dirty = true;
    }
    if dirty && write_migration_state(plugins_dir, &state).is_err() {
        return MigrationSnapshot::default();
    }
    build_snapshot(plugins_dir, specs, &state)
}

#[cfg(test)]
#[path = "builtin_migration_tests.rs"]
mod tests;
