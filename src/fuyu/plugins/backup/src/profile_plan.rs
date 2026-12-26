use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::scrub::{address_moves, is_blank, listed_keys, plan_plugin_config, take_local};
use crate::settings_backup::is_backup_key;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfilePlugin {
    pub id: String,
    pub source: String,
    pub enabled: bool,
    pub version: Option<String>,
    pub config: Option<Map<String, Value>>,
    pub config_omitted: Option<String>,
    pub config_local: Vec<String>,
    pub storage: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileBuiltin {
    pub enabled: bool,
    pub config: BTreeMap<String, Value>,
}

fn parse_profile_plugin(raw: &Value) -> Option<ProfilePlugin> {
    let obj = raw.as_object()?;
    Some(ProfilePlugin {
        id: obj.get("id")?.as_str()?.to_owned(),
        source: obj.get("source").and_then(Value::as_str).unwrap_or("market").to_owned(),
        enabled: obj.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        version: obj.get("version").and_then(Value::as_str).map(str::to_owned),
        config: obj.get("config").and_then(Value::as_object).cloned(),
        config_omitted: obj.get("configOmitted").and_then(Value::as_str).map(str::to_owned),
        config_local: obj
            .get("configLocal")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default(),
        storage: obj.get("storage").and_then(Value::as_object).cloned(),
    })
}

fn parse_profile_builtin(raw: &Value) -> Option<ProfileBuiltin> {
    let obj = raw.as_object()?;
    let config = obj
        .get("config")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    Some(ProfileBuiltin { enabled: obj.get("enabled").and_then(Value::as_bool).unwrap_or(true), config })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalPluginState {
    pub id: String,
    pub title: String,
    pub enabled: bool,
    pub latest_version: Option<String>,
    pub has_secrets: bool,
    pub config: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalBuiltinState {
    pub id: String,
    pub enabled: bool,
    pub config: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default)]
pub struct LocalEnv {
    pub platform: String,
    pub settings: BTreeMap<String, String>,
    pub installed: Vec<LocalPluginState>,
    pub builtins: Vec<LocalBuiltinState>,
    pub market_versions: BTreeMap<String, String>,
    pub plugin_secrets: BTreeSet<String>,
    pub plugin_configs: BTreeMap<String, Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressChange {
    pub id: String,
    pub key: String,
    pub value: String,
    pub current: Option<String>,
    pub held: bool,
    pub weaker: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAgain {
    pub id: String,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginSwitch {
    pub id: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuiltinChange {
    pub id: String,
    pub enabled: Option<bool>,
    pub config: Vec<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingChange {
    pub key: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutChange {
    pub plugin: String,
    pub command: String,
    pub keybinding: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SkippedItems {
    pub shortcuts: usize,
    pub storage: Vec<String>,
    pub signature: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfilePlan {
    pub from_app: String,
    pub from_platform: String,
    pub exported_at: String,
    pub install: Vec<ProfilePlugin>,
    pub manual: Vec<ProfilePlugin>,
    pub newer_major: Vec<String>,
    pub switches: Vec<PluginSwitch>,
    pub configs: Vec<ProfilePlugin>,
    pub addresses: Vec<AddressChange>,
    pub set_again: Vec<SetAgain>,
    pub builtins: Vec<BuiltinChange>,
    pub settings: Vec<SettingChange>,
    pub writes: BTreeMap<String, String>,
    pub shortcuts: Vec<ShortcutChange>,
    pub skipped: SkippedItems,
    pub machine_specific: Vec<String>,
}

impl ProfilePlan {
    pub fn is_empty(&self) -> bool {
        self.install.is_empty()
            && self.manual.is_empty()
            && self.switches.is_empty()
            && self.configs.is_empty()
            && self.builtins.is_empty()
            && self.settings.is_empty()
            && self.shortcuts.is_empty()
    }

    pub fn setting_change_count(&self) -> usize {
        self.settings.iter().map(|c| c.fields.len().max(1)).sum()
    }

    pub fn apply_steps(&self) -> usize {
        usize::from(!self.writes.is_empty())
            + self.builtins.len()
            + self.install.len()
            + self.switches.len()
            + self.configs.len()
            + self.shortcuts.len()
    }
}

fn is_shortcut_field(field: &str) -> bool {
    let low = field.to_ascii_lowercase();
    low.contains("shortcut") || low.ends_with("modifiers")
}

fn major_of(version: &str) -> Option<u64> {
    let trimmed = version.trim_start_matches(['^', '~']);
    let (major, _) = trimmed.split_once('.')?;
    major.parse::<u64>().ok()
}

fn crosses_platform(profile_platform: &str, local_platform: &str) -> bool {
    !profile_platform.is_empty() && !local_platform.is_empty() && profile_platform != local_platform
}

fn value_at<'a>(config: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    if let Some(direct) = config.get(path) {
        return Some(direct);
    }
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut current = config.get(first)?;
    for part in parts {
        current = current.as_object()?.get(part)?;
    }
    Some(current)
}

fn plan_setting_key(
    key: &str,
    incoming: &Value,
    current: Option<&str>,
    skip_shortcuts: bool,
    skipped_shortcuts: &mut usize,
) -> Option<(String, Vec<String>)> {
    if let Value::Object(inc_map) = incoming {
        let mut base = current
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            .and_then(|v| match v {
                Value::Object(m) => Some(m),
                _ => None,
            })
            .unwrap_or_default();
        let mut fields = Vec::new();
        for (field, val) in inc_map {
            if skip_shortcuts && is_shortcut_field(field) {
                if base.get(field) != Some(val) {
                    *skipped_shortcuts += 1;
                }
                continue;
            }
            if base.get(field) == Some(val) {
                continue;
            }
            base.insert(field.clone(), val.clone());
            fields.push(field.clone());
        }
        return (!fields.is_empty()).then(|| (Value::Object(base).to_string(), fields));
    }
    if skip_shortcuts && is_shortcut_field(key) {
        *skipped_shortcuts += 1;
        return None;
    }
    let write = match incoming {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    (current != Some(write.as_str())).then_some((write, Vec::new()))
}

pub fn plan_profile(profile: &Value, local: &LocalEnv, moved_addresses: &BTreeSet<String>) -> ProfilePlan {
    let from_app = profile.get("from").and_then(|f| f.get("app")).and_then(Value::as_str).unwrap_or("").to_owned();
    let from_platform =
        profile.get("from").and_then(|f| f.get("platform")).and_then(Value::as_str).unwrap_or("").to_owned();
    let exported_at = profile.get("exportedAt").and_then(Value::as_str).unwrap_or("").to_owned();
    let skip_shortcuts = crosses_platform(&from_platform, &local.platform);
    let mut skipped_shortcuts = 0usize;
    let mut plan = ProfilePlan {
        from_app,
        from_platform,
        exported_at,
        skipped: SkippedItems { shortcuts: 0, storage: Vec::new(), signature: profile.get("signature").is_some() },
        machine_specific: profile
            .get("machineSpecific")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default(),
        ..ProfilePlan::default()
    };

    if let Some(plugins) = profile.get("plugins").and_then(Value::as_array) {
        for raw in plugins {
            let Some(plugin) = parse_profile_plugin(raw) else {
                continue;
            };
            let here = local.installed.iter().find(|p| p.id == plugin.id);
            if plugin.source == "market" {
                let empty_map = Map::new();
                let current_cfg = here
                    .filter(|h| !h.config.is_empty())
                    .map(|h| &h.config)
                    .or_else(|| local.plugin_configs.get(&plugin.id))
                    .unwrap_or(&empty_map);
                let wanted_cfg = plugin.config.as_ref().unwrap_or(&empty_map);
                let has_secrets = here.is_some_and(|h| h.has_secrets) || local.plugin_secrets.contains(&plugin.id);
                let allow_move = moved_addresses.contains(&plugin.id);
                let mut wanted_copy = Value::Object(wanted_cfg.clone());
                let taken_local = take_local(&mut wanted_copy);
                let agreed = plan_plugin_config(wanted_cfg, current_cfg, has_secrets, true);
                let default_merge = plan_plugin_config(wanted_cfg, current_cfg, has_secrets, false);
                let effective_kept = if allow_move { &agreed.kept } else { &default_merge.kept };
                let stated_raw = Value::Array(plugin.config_local.iter().cloned().map(Value::String).collect());
                let mut set_again_keys: Vec<String> = listed_keys(Some(&stated_raw), taken_local)
                    .into_iter()
                    .filter(|k| value_at(current_cfg, k).is_none_or(is_blank))
                    .collect();
                for k in effective_kept {
                    if !set_again_keys.contains(k) {
                        set_again_keys.push(k.clone());
                    }
                }
                if !set_again_keys.is_empty() {
                    plan.set_again.push(SetAgain { id: plugin.id.clone(), keys: set_again_keys });
                }
                for (field, after_val) in &agreed.values {
                    let waits = default_merge.held.iter().any(|h| h == field);
                    let mut bmap = Map::new();
                    if let Some(cur) = current_cfg.get(field) {
                        bmap.insert(field.clone(), cur.clone());
                    }
                    let mut amap = Map::new();
                    amap.insert(field.clone(), after_val.clone());
                    let mut rows = address_moves(&bmap, &amap, waits);
                    for row in &mut rows {
                        if row.value.is_empty()
                            && let Some(raw_v) = value_at(&amap, &row.key)
                        {
                            row.value = match raw_v {
                                Value::String(s) => s.clone(),
                                Value::Number(n) => n.to_string(),
                                _ => String::new(),
                            };
                        }
                    }
                    if waits && rows.is_empty() {
                        rows.push(crate::scrub::AddressMove {
                            key: field.clone(),
                            value: String::new(),
                            current: None,
                            weaker: false,
                        });
                    }
                    for addr in rows {
                        plan.addresses.push(AddressChange {
                            id: plugin.id.clone(),
                            key: addr.key,
                            value: addr.value,
                            current: addr.current,
                            held: waits,
                            weaker: addr.weaker,
                        });
                    }
                }
            }
            if plugin.storage.is_some() {
                plan.skipped.storage.push(plugin.id.clone());
            }
            let offered_ver = local
                .market_versions
                .get(&plugin.id)
                .map(String::as_str)
                .or_else(|| here.and_then(|h| h.latest_version.as_deref()));
            if plugin.source == "market"
                && let (Some(wanted), Some(offered)) =
                    (plugin.version.as_deref().and_then(major_of), offered_ver.and_then(major_of))
                && offered > wanted
            {
                plan.newer_major.push(plugin.id.clone());
            }
            match here {
                None => {
                    if plugin.source == "manual" {
                        plan.manual.push(plugin);
                    } else {
                        plan.install.push(plugin);
                    }
                }
                Some(installed) => {
                    if installed.enabled != plugin.enabled {
                        plan.switches.push(PluginSwitch { id: plugin.id.clone(), enabled: plugin.enabled });
                    }
                    if plugin.config.as_ref().is_some_and(|c| !c.is_empty()) {
                        plan.configs.push(plugin);
                    }
                }
            }
        }
    }

    if let Some(builtins) = profile.get("builtins").and_then(Value::as_object) {
        for (id, raw) in builtins {
            let Some(wanted) = parse_profile_builtin(raw) else {
                continue;
            };
            let Some(current) = local.builtins.iter().find(|b| b.id == *id) else {
                continue;
            };
            let mut config = Vec::new();
            for (k, v) in wanted.config {
                if skip_shortcuts && is_shortcut_field(&k) {
                    if current.config.get(&k) != Some(&v) {
                        skipped_shortcuts += 1;
                    }
                    continue;
                }
                if current.config.get(&k) != Some(&v) {
                    config.push((k, v));
                }
            }
            let enabled = (current.enabled != wanted.enabled).then_some(wanted.enabled);
            if enabled.is_some() || !config.is_empty() {
                plan.builtins.push(BuiltinChange { id: id.clone(), enabled, config });
            }
        }
    }

    if let Some(settings) = profile.get("settings").and_then(Value::as_object) {
        for (key, incoming) in settings {
            if !is_backup_key(key) {
                continue;
            }
            let current = local.settings.get(key).map(String::as_str);
            if let Some((write, fields)) =
                plan_setting_key(key, incoming, current, skip_shortcuts, &mut skipped_shortcuts)
            {
                plan.writes.insert(key.clone(), write);
                plan.settings.push(SettingChange { key: key.clone(), fields });
            }
        }
    }

    if let Some(plugins) = profile.get("shortcuts").and_then(|s| s.get("plugins")).and_then(Value::as_object) {
        for (plugin, cmds) in plugins {
            let Some(cmds) = cmds.as_object() else {
                continue;
            };
            for (command, val) in cmds {
                if skip_shortcuts {
                    skipped_shortcuts += 1;
                } else {
                    plan.shortcuts.push(ShortcutChange {
                        plugin: plugin.clone(),
                        command: command.clone(),
                        keybinding: val.as_str().map(str::to_owned),
                    });
                }
            }
        }
    }

    plan.skipped.shortcuts = skipped_shortcuts;
    plan
}
