use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use serde_json::{Map, Value};

use crate::builtins::builtins_file::{self, Shape};

#[derive(Default)]
pub(super) struct YmlTargetMeta {
    pub present: bool,
    pub source: Option<String>,
    pub official: bool,
    pub verified: bool,
    pub unreviewed: bool,
    pub disabled: bool,
}

impl YmlTargetMeta {
    pub fn trust(&self, target_id: &str) -> Result<(), String> {
        if !self.present {
            return Err(format!(
                "{target_id} has no plugins.yml entry, so it is not a verified market install; reinstall it from the market"
            ));
        }
        let verified_source = match self.source.as_deref() {
            Some("market") => !self.unreviewed,
            Some("manual") => self.verified,
            _ => false,
        };
        if verified_source && self.official && target_id.starts_with("@fuyu/") {
            return Ok(());
        }
        Err(format!(
            "{target_id} is not a verified official @fuyu/ package (source {})",
            self.source.as_deref().unwrap_or("unknown")
        ))
    }
}

pub(super) struct YmlMigrationInfo {
    pub intact: bool,
    pub old_present: bool,
    pub old_disabled: bool,
    pub old_config: Map<String, Value>,
    pub target: YmlTargetMeta,
    pub disabled_ids: BTreeSet<String>,
}

pub(super) fn scalar_config(value: Option<&Value>) -> Map<String, Value> {
    let Some(Value::Object(obj)) = value else {
        return Map::new();
    };
    obj.iter()
        .filter(|(k, v)| {
            builtins_file::valid_key(k)
                && (v.is_boolean() || v.is_string() || v.as_f64().is_some_and(f64::is_finite))
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn unquote_yml(value: &str) -> String {
    let trimmed = value
        .split_once(" #")
        .map_or(value, |(head, _)| head)
        .trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        if trimmed.starts_with('"') {
            if let Ok(Value::String(parsed)) = serde_json::from_str::<Value>(trimmed) {
                return parsed;
            }
        }
        return trimmed[1..trimmed.len() - 1].to_owned();
    }
    trimmed.to_owned()
}

fn parse_block_items(raw: &str) -> Vec<BTreeMap<String, String>> {
    let mut list = Vec::new();
    let mut current: Option<BTreeMap<String, String>> = None;
    for line in raw.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line
            .strip_prefix("- ")
            .or_else(|| (line == "-").then_some(""))
        {
            if let Some(done) = current.take() {
                list.push(done);
            }
            let mut map = BTreeMap::new();
            if let Some((k, v)) = rest.split_once(':') {
                map.insert(k.trim().to_owned(), unquote_yml(v));
            }
            current = Some(map);
        } else if let Some(inner) = line
            .strip_prefix("  ")
            .filter(|s| !s.starts_with(' ') && !s.starts_with('#'))
        {
            if let (Some(map), Some((k, v))) = (current.as_mut(), inner.split_once(':')) {
                map.insert(k.trim().to_owned(), unquote_yml(v));
            }
        }
    }
    if let Some(done) = current {
        list.push(done);
    }
    list
}

pub(super) fn read_yml_info(yml_file: &Path, old_id: &str, target_id: &str) -> YmlMigrationInfo {
    let raw = match fs::read_to_string(yml_file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => {
            return YmlMigrationInfo {
                intact: false,
                old_present: false,
                old_disabled: false,
                old_config: Map::new(),
                target: YmlTargetMeta::default(),
                disabled_ids: BTreeSet::new(),
            };
        }
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" {
        return YmlMigrationInfo {
            intact: true,
            old_present: false,
            old_disabled: false,
            old_config: Map::new(),
            target: YmlTargetMeta::default(),
            disabled_ids: BTreeSet::new(),
        };
    }
    if trimmed.starts_with('[') {
        let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) else {
            return YmlMigrationInfo {
                intact: false,
                old_present: false,
                old_disabled: false,
                old_config: Map::new(),
                target: YmlTargetMeta::default(),
                disabled_ids: BTreeSet::new(),
            };
        };
        let mut old_present = false;
        let mut old_disabled = false;
        let mut old_config = Map::new();
        let mut target = YmlTargetMeta::default();
        let mut disabled_ids = BTreeSet::new();
        for item in &arr {
            let Some(obj) = item.as_object() else { continue };
            let Some(id) = obj.get("id").and_then(Value::as_str) else {
                continue;
            };
            let dis = obj.get("disabled").and_then(Value::as_bool) == Some(true);
            if dis {
                disabled_ids.insert(id.to_owned());
            }
            if id == old_id {
                old_present = true;
                old_disabled = dis;
                old_config = scalar_config(obj.get("config"));
            } else if id == target_id {
                target = YmlTargetMeta {
                    present: true,
                    source: obj.get("source").and_then(Value::as_str).map(str::to_owned),
                    official: obj.get("official").and_then(Value::as_bool) == Some(true),
                    verified: obj.get("verified").and_then(Value::as_bool) == Some(true),
                    unreviewed: obj.get("unreviewed").and_then(Value::as_bool) == Some(true),
                    disabled: dis,
                };
            }
        }
        return YmlMigrationInfo {
            intact: true,
            old_present,
            old_disabled,
            old_config,
            target,
            disabled_ids,
        };
    }
    if builtins_file::shape(&raw) != Shape::Block {
        return YmlMigrationInfo {
            intact: false,
            old_present: false,
            old_disabled: false,
            old_config: Map::new(),
            target: YmlTargetMeta::default(),
            disabled_ids: BTreeSet::new(),
        };
    }
    let mut configs = builtins_file::configs(&raw);
    let disabled_ids = builtins_file::disabled_ids(&raw);
    let mut old_present = false;
    let mut old_disabled = false;
    let mut target = YmlTargetMeta::default();
    for block in parse_block_items(&raw) {
        let Some(id) = block.get("id").map(String::as_str) else {
            continue;
        };
        let dis = block
            .get("disabled")
            .and_then(|v| builtins_file::flag(v))
            .unwrap_or(false);
        if id == old_id {
            old_present = true;
            old_disabled = dis;
        } else if id == target_id {
            target = YmlTargetMeta {
                present: true,
                source: block.get("source").cloned(),
                official: block
                    .get("official")
                    .and_then(|v| builtins_file::flag(v))
                    .unwrap_or(false),
                verified: block
                    .get("verified")
                    .and_then(|v| builtins_file::flag(v))
                    .unwrap_or(false),
                unreviewed: block
                    .get("unreviewed")
                    .and_then(|v| builtins_file::flag(v))
                    .unwrap_or(false),
                disabled: dis,
            };
        }
    }
    YmlMigrationInfo {
        intact: true,
        old_present,
        old_disabled,
        old_config: configs.remove(old_id).unwrap_or_default(),
        target,
        disabled_ids,
    }
}

pub(super) fn set_entry_disabled(yml_file: &Path, id: &str, disabled: bool) -> Result<bool, String> {
    let raw = match fs::read_to_string(yml_file) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err.to_string()),
    };
    let trimmed = raw.trim();
    let next = if trimmed.starts_with('[') && trimmed != "[]" {
        let Value::Array(mut arr) = serde_json::from_str::<Value>(&raw).map_err(|e| e.to_string())? else {
            return Err("plugins.yml is not a list of entries".to_owned());
        };
        let found = arr
            .iter_mut()
            .filter_map(Value::as_object_mut)
            .find(|obj| obj.get("id").and_then(Value::as_str) == Some(id));
        match (found, disabled) {
            (Some(obj), true) => {
                obj.insert("disabled".to_owned(), Value::Bool(true));
            }
            (Some(obj), false) => {
                obj.remove("disabled");
            }
            (None, true) => {
                let mut obj = Map::new();
                obj.insert("id".to_owned(), Value::String(id.to_owned()));
                obj.insert("disabled".to_owned(), Value::Bool(true));
                arr.push(Value::Object(obj));
            }
            (None, false) => return Ok(false),
        }
        format!(
            "{}\n",
            serde_json::to_string_pretty(&Value::Array(arr)).map_err(|e| e.to_string())?
        )
    } else {
        builtins_file::set_disabled(&raw, id, disabled)?
    };
    if next == raw {
        return Ok(false);
    }
    fuyu_base::fs_write::replace_file_durably(yml_file, next.as_bytes()).map_err(|e| e.to_string())?;
    Ok(true)
}
