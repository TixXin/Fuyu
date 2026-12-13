use std::{
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;

pub const PLUGIN_PACKAGE_OPEN_EVENT: &str = "plugin-package-open";
pub const MAX_PACKAGE_BYTES: u64 = 20 * 1024 * 1024;

static PENDING_PACKAGE: Mutex<Option<PathBuf>> = Mutex::new(None);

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
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PACKAGE_BYTES {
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

pub fn find_in_args<I, S>(args: I, cwd: Option<&Path>) -> Option<PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().find_map(|arg| resolve_arg_path(arg.as_ref(), cwd))
}

pub fn split_opened_urls(urls: &[reqwest::Url]) -> (Option<PathBuf>, Vec<reqwest::Url>) {
    let mut found: Option<PathBuf> = None;
    let mut rest: Vec<reqwest::Url> = Vec::new();
    for url in urls {
        if url.scheme() == "file" {
            if let Ok(path) = url.to_file_path() {
                if has_fuyu_extension(&path) {
                    if found.is_none() {
                        found = validate_package_file(&path);
                    }
                    continue;
                }
            }
        }
        rest.push(url.clone());
    }
    (found, rest)
}

pub fn store_pending_path(path: PathBuf) {
    *PENDING_PACKAGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(path);
}

pub fn take_pending_path() -> Option<PathBuf> {
    PENDING_PACKAGE.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn read_package_file(path: &Path) -> Result<PendingPluginPackage, String> {
    if !has_fuyu_extension(path) {
        return Err("Only .fuyu plugin packages can be opened.".to_string());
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
    Ok(PendingPluginPackage {
        file_name,
        base64: encode_base64(&bytes),
    })
}

#[cfg(test)]
#[path = "package_open_tests.rs"]
mod tests;
