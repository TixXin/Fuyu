use std::{
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use fuyu_base::user_error::UserError;
use serde::Serialize;

use super::node_import::require_trusted_import_window;

pub const PLUGIN_PACKAGE_OPEN_EVENT: &str = "plugin-package-open";
pub const MAX_PACKAGE_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_BATCH_PACKAGES: usize = 32;
pub const MAX_BATCH_TOTAL_BYTES: u64 = 100 * 1024 * 1024;

static PENDING_PACKAGES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPluginPackage {
    pub file_name: String,
    pub base64: String,
}

pub fn has_fuyu_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("fuyu"))
}

pub fn validate_package_file(path: &Path) -> Option<PathBuf> {
    if !has_fuyu_extension(path) {
        return None;
    }
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() || metadata.len() > MAX_PACKAGE_BYTES {
        return None;
    }
    Some(path.to_path_buf())
}

pub fn resolve_arg_path(raw: &OsStr, cwd: Option<&Path>) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    if let Some(text) = raw.to_str() {
        if let Ok(url) = reqwest::Url::parse(text) {
            if url.scheme() == "file" {
                return url.to_file_path().ok().and_then(|path| validate_package_file(&path));
            }
        }
    }
    let candidate = Path::new(raw);
    if !has_fuyu_extension(candidate) {
        return None;
    }
    let resolved = if candidate.is_relative() {
        match cwd.filter(|dir| !dir.as_os_str().is_empty()) {
            Some(base) => base.join(candidate),
            None => std::env::current_dir()
                .ok()
                .map_or_else(|| candidate.to_path_buf(), |base| base.join(candidate)),
        }
    } else {
        candidate.to_path_buf()
    };
    validate_package_file(&resolved)
}

pub fn find_all_in_args<I, S>(args: I, cwd: Option<&Path>) -> Vec<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut found = Vec::new();
    for arg in args {
        if found.len() >= MAX_BATCH_PACKAGES {
            break;
        }
        if let Some(path) = resolve_arg_path(arg.as_ref(), cwd) {
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

pub fn find_in_args<I, S>(args: I, cwd: Option<&Path>) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    find_all_in_args(args, cwd).into_iter().next()
}

pub fn split_all_opened_urls(urls: &[reqwest::Url]) -> (Vec<PathBuf>, Vec<reqwest::Url>) {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut rest: Vec<reqwest::Url> = Vec::new();
    for url in urls {
        if url.scheme() == "file" {
            if let Ok(path) = url.to_file_path() {
                if has_fuyu_extension(&path) {
                    if found.len() < MAX_BATCH_PACKAGES {
                        if let Some(valid) = validate_package_file(&path) {
                            if !found.contains(&valid) {
                                found.push(valid);
                            }
                        }
                    }
                    continue;
                }
            }
        }
        rest.push(url.clone());
    }
    (found, rest)
}

pub fn split_opened_urls(urls: &[reqwest::Url]) -> (Option<PathBuf>, Vec<reqwest::Url>) {
    let (found, rest) = split_all_opened_urls(urls);
    (found.into_iter().next(), rest)
}

pub fn store_pending_paths(paths: Vec<PathBuf>) {
    let mut queue = PENDING_PACKAGES.lock().unwrap_or_else(PoisonError::into_inner);
    queue.clear();
    for path in paths {
        if queue.len() >= MAX_BATCH_PACKAGES {
            break;
        }
        if !queue.contains(&path) {
            queue.push(path);
        }
    }
}

pub fn enqueue_pending_paths(paths: Vec<PathBuf>) {
    let mut queue = PENDING_PACKAGES.lock().unwrap_or_else(PoisonError::into_inner);
    for path in paths {
        if queue.len() >= MAX_BATCH_PACKAGES {
            break;
        }
        if !queue.contains(&path) {
            queue.push(path);
        }
    }
}

pub fn store_pending_path(path: PathBuf) {
    store_pending_paths(vec![path]);
}

pub fn take_pending_path() -> Option<PathBuf> {
    take_pending_paths().into_iter().next()
}

pub fn take_pending_paths() -> Vec<PathBuf> {
    let mut queue = PENDING_PACKAGES.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *queue)
}

pub fn take_pending_path_for_window(label: &str) -> Result<Option<PathBuf>, UserError> {
    require_trusted_import_window(label)?;
    Ok(take_pending_path())
}

pub fn take_pending_paths_for_window(label: &str) -> Result<Vec<PathBuf>, UserError> {
    require_trusted_import_window(label)?;
    Ok(take_pending_paths())
}

pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

fn read_package_bytes(path: &Path) -> Result<(String, Vec<u8>), String> {
    if !has_fuyu_extension(path) {
        return Err("Only .fuyu plugin packages can be opened.".to_string());
    }
    let link_metadata = std::fs::symlink_metadata(path)
        .map_err(|error| format!("Could not inspect plugin package {}: {error}", path.display()))?;
    if link_metadata.file_type().is_symlink() {
        return Err("Plugin package path cannot be a symbolic link.".to_string());
    }
    if !link_metadata.file_type().is_file() {
        return Err("Plugin package path is not a regular file.".to_string());
    }
    let file = std::fs::File::open(path)
        .map_err(|error| format!("Could not open plugin package {}: {error}", path.display()))?;
    let metadata = file
        .metadata()
        .map_err(|error| format!("Could not inspect plugin package {}: {error}", path.display()))?;
    if !metadata.is_file() {
        return Err("Plugin package path is not a regular file.".to_string());
    }
    if metadata.len() > MAX_PACKAGE_BYTES {
        return Err("Plugin package exceeds the 20 MB size limit.".to_string());
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
    file.take(MAX_PACKAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read plugin package {}: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err("Plugin package exceeds the 20 MB size limit.".to_string());
    }
    let file_name = path
        .file_name()
        .map_or_else(|| "package.fuyu".to_string(), |name| name.to_string_lossy().into_owned());
    Ok((file_name, bytes))
}

pub fn read_package_file(path: &Path) -> Result<PendingPluginPackage, String> {
    let (file_name, bytes) = read_package_bytes(path)?;
    Ok(PendingPluginPackage {
        file_name,
        base64: encode_base64(&bytes),
    })
}

pub fn read_package_files(paths: &[PathBuf]) -> Result<Vec<PendingPluginPackage>, String> {
    if paths.len() > MAX_BATCH_PACKAGES {
        return Err(format!("Cannot open more than {MAX_BATCH_PACKAGES} .fuyu packages at once."));
    }
    let mut total_bytes = 0u64;
    let mut seen: Vec<PathBuf> = Vec::with_capacity(paths.len());
    let mut packages = Vec::with_capacity(paths.len());
    for path in paths {
        if seen.contains(path) {
            continue;
        }
        let (file_name, bytes) = read_package_bytes(path)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        if total_bytes > MAX_BATCH_TOTAL_BYTES {
            return Err("Selected .fuyu packages exceed the 100 MB batch size limit.".to_string());
        }
        seen.push(path.clone());
        packages.push(PendingPluginPackage {
            file_name,
            base64: encode_base64(&bytes),
        });
    }
    Ok(packages)
}

#[cfg(test)]
#[path = "package_open_tests.rs"]
mod tests;
