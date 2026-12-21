use std::{
    fmt::Write as _,
    fs,
    io::Read as _,
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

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

fn hex(digest: &[u8]) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256_file(path: &Path) -> Result<(u64, String), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    let mut size = 0_u64;
    loop {
        let read = file.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
        size += read as u64;
    }
    Ok((size, hex(&hasher.finalize())))
}

pub(super) struct DataFileItem {
    pub rel: String,
    pub full: PathBuf,
    pub size: u64,
    pub sha256: String,
}

fn walk_data_tree(
    dir: &Path,
    prefix: &str,
    on_file: &mut dyn FnMut(PathBuf, String, &fs::Metadata) -> Result<(), String>,
) -> Result<(), String> {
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
            walk_data_tree(&full, &rel, on_file)?;
        } else if item_meta.is_file() {
            on_file(full, rel, &item_meta)?;
        }
    }
    Ok(())
}

pub(super) fn data_fingerprint(src_dir: &Path) -> Result<String, String> {
    if !src_dir.exists() {
        return Ok("missing".to_owned());
    }
    let (mut count, mut size, mut latest) = (0_u64, 0_u64, 0_u128);
    walk_data_tree(src_dir, "", &mut |_, _, meta| {
        count += 1;
        size += meta.len();
        let modified = meta
            .modified()
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis());
        latest = latest.max(modified);
        Ok(())
    })?;
    Ok(format!("{count}:{size}:{latest}"))
}

pub(super) fn verify_data_tree(src_dir: &Path) -> Result<Vec<DataFileItem>, String> {
    if !src_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    walk_data_tree(src_dir, "", &mut |full, rel, _| {
        if rel == CONFIG_FILE || rel == STORAGE_FILE {
            let bytes = fs::read(&full).map_err(|e| e.to_string())?;
            let parsed: Value = serde_json::from_slice(&bytes)
                .map_err(|e| format!("invalid JSON in {rel}: {e}"))?;
            if !parsed.is_object() {
                return Err(format!("{rel} must contain a JSON object"));
            }
        }
        let (size, sha256) = sha256_file(&full)?;
        out.push(DataFileItem { rel, full, size, sha256 });
        Ok(())
    })?;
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
        let bytes = fs::read(&item.full).map_err(|e| e.to_string())?;
        if bytes.len() as u64 != item.size || hex(&Sha256::digest(&bytes)) != item.sha256 {
            return Err(format!("{} changed while it was being copied", item.rel));
        }
        fuyu_base::fs_write::replace_file(&dst_file, &bytes).map_err(|e| e.to_string())?;
        drop(bytes);
        let (size, sha256) = sha256_file(&dst_file)?;
        if size != item.size || sha256 != item.sha256 {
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
