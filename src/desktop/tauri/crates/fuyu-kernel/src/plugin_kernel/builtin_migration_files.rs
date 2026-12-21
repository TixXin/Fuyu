use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::builtins::builtins_file::{self, Shape};

const PACKAGES_DIR: &str = "packages";
const KEYBINDINGS_FILE: &str = "keybindings.json";
const CONFIG_FILE: &str = "config.json";
const STORAGE_FILE: &str = "storage.json";

fn valid_segment(part: &str) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    part.len() <= 128
        && !part.ends_with('.')
        && (first.is_ascii_alphanumeric() || first == '@' || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '-'))
}

pub fn plugin_subdir(root: &Path, plugin_id: &str) -> Result<PathBuf, String> {
    let parts: Vec<&str> = plugin_id.split('/').collect();
    let scoped = parts.len() == 2 && parts[0].starts_with('@');
    if !(parts.len() == 1 || scoped) || !parts.iter().all(|part| valid_segment(part)) {
        return Err(format!("invalid plugin folder id {plugin_id}"));
    }
    let mut out = root.to_path_buf();
    for part in parts {
        out.push(part);
    }
    Ok(out)
}

pub(super) struct TargetPackageCheck {
    pub installed: bool,
    pub valid: bool,
    pub version: Option<String>,
    pub reason: Option<String>,
}

fn check_rel_entry(real_root: &Path, field: &str, rel_path: &str) -> Result<(), String> {
    if rel_path.is_empty()
        || rel_path.contains('\\')
        || rel_path.starts_with('/')
        || rel_path
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(format!("unsafe {field} path {rel_path}"));
    }
    let mut candidate = real_root.to_path_buf();
    for seg in rel_path.split('/') {
        candidate.push(seg);
    }
    let meta = fs::symlink_metadata(&candidate)
        .map_err(|_| format!("missing {field} file ({rel_path})"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!("{field} ({rel_path}) is not a regular file"));
    }
    let resolved = fs::canonicalize(&candidate)
        .map_err(|_| format!("could not resolve {field} ({rel_path})"))?;
    if !resolved.starts_with(real_root) || resolved == real_root {
        return Err(format!("{field} ({rel_path}) escapes package root"));
    }
    Ok(())
}

pub(super) fn inspect_target_package(plugins_dir: &Path, target_id: &str) -> TargetPackageCheck {
    let Ok(pkg_dir) = plugin_subdir(&plugins_dir.join(PACKAGES_DIR), target_id) else {
        return TargetPackageCheck {
            installed: false,
            valid: false,
            version: None,
            reason: Some(format!("invalid target id {target_id}")),
        };
    };
    let Ok(meta) = fs::symlink_metadata(&pkg_dir) else {
        return TargetPackageCheck {
            installed: false,
            valid: false,
            version: None,
            reason: None,
        };
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return TargetPackageCheck {
            installed: true,
            valid: false,
            version: None,
            reason: Some(format!("{target_id} package folder is not a real directory")),
        };
    }
    let Ok(real_root) = fs::canonicalize(&pkg_dir) else {
        return TargetPackageCheck {
            installed: true,
            valid: false,
            version: None,
            reason: Some(format!("could not resolve {target_id} package directory")),
        };
    };
    let Ok(pkg_raw) = fs::read_to_string(real_root.join("package.json")) else {
        return TargetPackageCheck {
            installed: true,
            valid: false,
            version: None,
            reason: Some(format!("missing package.json in {target_id}")),
        };
    };
    let Ok(Value::Object(pkg)) = serde_json::from_str::<Value>(&pkg_raw) else {
        return TargetPackageCheck {
            installed: true,
            valid: false,
            version: None,
            reason: Some(format!("invalid package.json in {target_id}")),
        };
    };
    let name = pkg.get("name").and_then(Value::as_str).unwrap_or("");
    let version = pkg
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if name != target_id || version.is_none() {
        return TargetPackageCheck {
            installed: true,
            valid: false,
            version,
            reason: Some(format!("package.json identity mismatch for {target_id}")),
        };
    }
    if let Some(Value::Object(app)) = pkg.get("fuyu").or_else(|| pkg.get("cordis")) {
        if let Some(host_rel) = app.get("host").and_then(Value::as_str) {
            if let Err(why) = check_rel_entry(&real_root, "host", host_rel) {
                return TargetPackageCheck {
                    installed: true,
                    valid: false,
                    version,
                    reason: Some(why),
                };
            }
        }
        if let Some(Value::Object(clients)) = app.get("client") {
            for (win, val) in clients {
                if let Some(rel) = val.as_str() {
                    if let Err(why) = check_rel_entry(&real_root, &format!("client.{win}"), rel) {
                        return TargetPackageCheck {
                            installed: true,
                            valid: false,
                            version,
                            reason: Some(why),
                        };
                    }
                }
            }
        }
    }
    TargetPackageCheck {
        installed: true,
        valid: true,
        version,
        reason: None,
    }
}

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
    pub fn trusted(&self) -> bool {
        if !self.present {
            return true;
        }
        if self.unreviewed {
            return false;
        }
        match self.source.as_deref() {
            Some("market") => self.official,
            Some("manual") => self.verified && self.official,
            _ => false,
        }
    }
}

pub(super) struct YmlMigrationInfo {
    pub intact: bool,
    pub is_json: bool,
    pub raw: String,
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
                is_json: false,
                raw: String::new(),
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
            is_json: false,
            raw,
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
                is_json: true,
                raw,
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
            is_json: true,
            raw,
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
            is_json: false,
            raw,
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
        is_json: false,
        raw,
        old_present,
        old_disabled,
        old_config: configs.remove(old_id).unwrap_or_default(),
        target,
        disabled_ids,
    }
}

pub(super) fn ensure_target_in_yml(
    yml_file: &Path,
    info: &YmlMigrationInfo,
    target_id: &str,
    disabled: bool,
) -> Result<(), String> {
    if !info.intact || info.target.present {
        return Ok(());
    }
    if let Some(parent) = yml_file.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if info.is_json {
        let mut arr: Vec<Value> = if info.raw.trim().is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&info.raw).map_err(|e| e.to_string())?
        };
        let mut obj = Map::new();
        obj.insert("id".to_owned(), Value::String(target_id.to_owned()));
        obj.insert("source".to_owned(), Value::String("market".to_owned()));
        obj.insert("official".to_owned(), Value::Bool(true));
        if disabled {
            obj.insert("disabled".to_owned(), Value::Bool(true));
        }
        arr.push(Value::Object(obj));
        let encoded = serde_json::to_string_pretty(&arr).map_err(|e| e.to_string())?;
        return fuyu_base::fs_write::replace_file(yml_file, format!("{encoded}\n").as_bytes())
            .map_err(|e| e.to_string());
    }
    let eol = if info.raw.contains("\r\n") { "\r\n" } else { "\n" };
    let all_empty = info
        .raw
        .lines()
        .all(|l| l.trim().is_empty() || l.trim() == "[]" || l.trim().starts_with('#'));
    let mut lines: Vec<String> = info
        .raw
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .filter(|l| !(all_empty && l.trim() == "[]"))
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let quoted_id = serde_json::to_string(target_id).map_err(|e| e.to_string())?;
    lines.push(format!("- id: {quoted_id}"));
    lines.push("  source: market".to_owned());
    lines.push("  official: true".to_owned());
    if disabled {
        lines.push("  disabled: true".to_owned());
    }
    let next = format!("{}{eol}", lines.join(eol));
    fuyu_base::fs_write::replace_file(yml_file, next.as_bytes()).map_err(|e| e.to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(super) struct DataFileItem {
    pub rel: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
}

pub(super) fn verify_data_tree(src_dir: &Path) -> Result<Vec<DataFileItem>, String> {
    if !src_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<DataFileItem>) -> Result<(), String> {
        let meta = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "refusing non-directory or symlink in data: {}",
                dir.display()
            ));
        }
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.ends_with(".tmp") {
                continue;
            }
            let full = entry.path();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let item_meta = fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
            if item_meta.file_type().is_symlink() {
                return Err(format!("refusing symbolic link in plugin data: {rel}"));
            }
            if item_meta.is_dir() {
                walk(&full, &rel, out)?;
            } else if item_meta.is_file() {
                let bytes = fs::read(&full).map_err(|e| e.to_string())?;
                if rel == CONFIG_FILE || rel == STORAGE_FILE {
                    let parsed: Value = serde_json::from_slice(&bytes)
                        .map_err(|e| format!("invalid JSON in {rel}: {e}"))?;
                    if !parsed.is_object() {
                        return Err(format!("{rel} must contain a JSON object"));
                    }
                }
                let sha256 = sha256_hex(&bytes);
                out.push(DataFileItem { rel, bytes, sha256 });
            }
        }
        Ok(())
    }
    walk(src_dir, "", &mut out)?;
    Ok(out)
}

pub(super) fn copy_and_verify_data_tree(
    data_root: &Path,
    old_id: &str,
    target_id: &str,
    seed_config: &Map<String, Value>,
) -> Result<(), String> {
    let src_dir = plugin_subdir(data_root, old_id)?;
    let dst_dir = plugin_subdir(data_root, target_id)?;
    let files = verify_data_tree(&src_dir)?;
    for item in files {
        let mut dst_file = dst_dir.clone();
        for seg in item.rel.split('/') {
            dst_file.push(seg);
        }
        if dst_file.exists() {
            continue;
        }
        if let Some(parent) = dst_file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fuyu_base::fs_write::replace_file(&dst_file, &item.bytes).map_err(|e| e.to_string())?;
        let verify = fs::read(&dst_file).map_err(|e| e.to_string())?;
        if verify.len() != item.bytes.len() || sha256_hex(&verify) != item.sha256 {
            return Err(format!("checksum mismatch after copying {}", item.rel));
        }
    }
    let dst_config = dst_dir.join(CONFIG_FILE);
    if !seed_config.is_empty() && !dst_config.exists() {
        fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;
        let encoded = serde_json::to_string_pretty(&Value::Object(seed_config.clone()))
            .map_err(|e| e.to_string())?;
        fuyu_base::fs_write::replace_file(&dst_config, format!("{encoded}\n").as_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn migrate_keybindings(plugins_dir: &Path, old_id: &str, target_id: &str) -> bool {
    let file = plugins_dir.join(KEYBINDINGS_FILE);
    let Ok(raw) = fs::read_to_string(&file) else {
        return false;
    };
    let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let Some(Value::Object(old_map)) = root.get(old_id).cloned() else {
        return false;
    };
    let mut target_map = root
        .get(target_id)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;
    for (cmd, val) in old_map {
        if val.as_str().is_some_and(|s| !s.trim().is_empty()) && !target_map.contains_key(&cmd) {
            target_map.insert(cmd, val);
            changed = true;
        }
    }
    if !changed {
        return false;
    }
    root.insert(target_id.to_owned(), Value::Object(target_map));
    let Ok(encoded) = serde_json::to_string_pretty(&Value::Object(root)) else {
        return false;
    };
    fuyu_base::fs_write::replace_file(&file, format!("{encoded}\n").as_bytes()).is_ok()
}
