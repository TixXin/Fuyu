use std::{
    ffi::OsStr,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use flate2::read::GzDecoder;
use serde::Serialize;
use tauri::AppHandle;

use super::market_link;
use crate::user_error::UserError;

pub(crate) const ACTION_IMPORT_EVENT: &str = "action-import-requested";
pub(crate) const MAX_IMPORT_LINK_LENGTH: usize = 8 * 1024;
pub(crate) const MAX_ACTION_BYTES: usize = 64 * 1024;
const MAX_INSTALL_LINK_LENGTH: usize = 512;
const MAX_EXPORT_NAME_CHARS: usize = 120;
const LEGACY_MARKER: &str = ".fuyu-action";
const ACTION_SUFFIX: &str = ".fuyuaction";
const SETTINGS_SECTION: &str = "actions";
const COLD_START_DELAY: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ActionOpen {
    Install(String),
    Link(String),
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(crate) enum ActionRequest {
    Install {
        id: String,
    },
    Link {
        text: String,
    },
    File {
        #[serde(rename = "fileName")]
        file_name: String,
        text: String,
    },
}

static PENDING: Mutex<Option<ActionOpen>> = Mutex::new(None);

pub(crate) fn init() {
    #[cfg(windows)]
    {
        if crate::dev_lane::lane().is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let command = format!("\"{}\" \"%1\"", exe.display());
        if let Err(error) = crate::win32::url_protocol::register_open_with(".json", "Fuyu.ActionFile", "Fuyu Action", &command) {
            eprintln!("could not offer Fuyu for older .fuyu-action.json files: {error}");
        }
    }
}

pub(crate) fn parse_action_link(link: &str) -> Option<ActionOpen> {
    if link.len() > MAX_IMPORT_LINK_LENGTH || link.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return None;
    }
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(market_link::SCHEME) {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let mut parts = path.trim_end_matches('/').split('/');
    let (authority, verb) = (parts.next()?, parts.next()?);
    if !authority.eq_ignore_ascii_case("action") {
        return None;
    }
    if verb.eq_ignore_ascii_case("install") {
        let (scope, name) = (parts.next()?, parts.next()?);
        if parts.next().is_some() || link.len() > MAX_INSTALL_LINK_LENGTH {
            return None;
        }
        return market_link::package_name(scope, name).map(ActionOpen::Install);
    }
    if !verb.eq_ignore_ascii_case("import") || parts.next().is_some() {
        return None;
    }
    let mut data = None;
    for pair in query?.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if key == "d" && data.replace(value).is_some() {
            return None;
        }
    }
    decode_action_data(data?).map(ActionOpen::Link)
}

pub(crate) fn decode_action_data(value: &str) -> Option<String> {
    let value = value.trim_end_matches('=');
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_') {
        return None;
    }
    let packed = URL_SAFE_NO_PAD.decode(value).ok()?;
    let mut bytes = Vec::new();
    GzDecoder::new(packed.as_slice())
        .take(MAX_ACTION_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_ACTION_BYTES {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    serde_json::from_str::<serde_json::Value>(&text).ok()?.is_object().then_some(text)
}

pub(crate) fn is_action_file_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(ACTION_SUFFIX) || (lower.ends_with(".json") && lower.contains(LEGACY_MARKER))
}

fn action_file(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    if !is_action_file_name(name) {
        return None;
    }
    std::fs::metadata(path).ok()?.is_file().then(|| path.to_path_buf())
}

pub(super) fn resolve_arg(raw: &OsStr, cwd: Option<&Path>) -> Option<ActionOpen> {
    if raw.is_empty() {
        return None;
    }
    if let Some(text) = raw.to_str() {
        if let Some(found) = parse_action_link(text) {
            return Some(found);
        }
        if let Ok(url) = tauri::Url::parse(text) {
            if url.scheme() == "file" {
                return url.to_file_path().ok().and_then(|path| action_file(&path)).map(ActionOpen::File);
            }
        }
    }
    let candidate = Path::new(raw);
    if !candidate.file_name().and_then(OsStr::to_str).is_some_and(is_action_file_name) {
        return None;
    }
    let resolved = match cwd.filter(|dir| !dir.as_os_str().is_empty()) {
        Some(base) if candidate.is_relative() => base.join(candidate),
        _ => candidate.to_path_buf(),
    };
    action_file(&resolved).map(ActionOpen::File)
}

pub(crate) fn find_in_args<I, S>(args: I, cwd: Option<&Path>) -> Option<ActionOpen>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().find_map(|arg| resolve_arg(arg.as_ref(), cwd))
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn split_opened_urls(urls: &[tauri::Url]) -> (Option<ActionOpen>, Vec<tauri::Url>) {
    let mut found = None;
    let mut rest = Vec::new();
    for url in urls {
        let matched = if url.scheme() == "file" {
            url.to_file_path().ok().and_then(|path| action_file(&path)).map(ActionOpen::File)
        } else {
            parse_action_link(url.as_str())
        };
        match matched {
            Some(open) if found.is_none() => found = Some(open),
            Some(_) => {}
            None => rest.push(url.clone()),
        }
    }
    (found, rest)
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (found, rest) = split_opened_urls(urls);
    if let Some(request) = found {
        open(app, request, market_link::is_cold_start());
    }
    rest
}

pub(super) fn store_pending(request: ActionOpen) {
    *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = Some(request);
}

pub(super) fn take_pending() -> Option<ActionOpen> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub(crate) fn open(app: &AppHandle, request: ActionOpen, cold_start: bool) {
    store_pending(request);
    let app = app.clone();
    let spawned = thread::Builder::new().name("action-link".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        market_link::reveal_settings(&app, SETTINGS_SECTION, ACTION_IMPORT_EVENT);
    });
    if let Err(error) = spawned {
        eprintln!("could not open an action link: {error}");
    }
}

pub(super) fn read_action_file(path: &Path) -> Result<ActionRequest, UserError> {
    let read_error = |error: std::io::Error| {
        UserError::new("file.read", format!("Could not read {}.", path.display()))
            .arg("path", path.display().to_string())
            .detail(error)
    };
    let file = std::fs::File::open(path).map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take(MAX_ACTION_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(read_error)?;
    if bytes.len() > MAX_ACTION_BYTES {
        return Err(UserError::new("actionFile.tooLarge", format!("{} is larger than 64 KB.", path.display())).arg("path", path.display().to_string()));
    }
    let file_name = path.file_name().map_or_else(|| "action.fuyuaction".to_string(), |name| name.to_string_lossy().into_owned());
    let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
    Ok(ActionRequest::File { file_name, text })
}

pub(super) fn request_of(open: ActionOpen) -> Result<ActionRequest, UserError> {
    match open {
        ActionOpen::Install(id) => Ok(ActionRequest::Install { id }),
        ActionOpen::Link(text) => Ok(ActionRequest::Link { text }),
        ActionOpen::File(path) => read_action_file(&path),
    }
}

pub(super) fn is_export_name(file_name: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(ACTION_SUFFIX) else {
        return false;
    };
    !stem.is_empty()
        && !stem.starts_with('.')
        && !stem.ends_with(['.', ' '])
        && file_name.chars().count() <= MAX_EXPORT_NAME_CHARS
        && !stem.contains("..")
        && !stem.chars().any(|ch| ch.is_control() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

pub(super) fn is_export_content(content: &str) -> bool {
    content.len() <= MAX_ACTION_BYTES && serde_json::from_str::<serde_json::Value>(content).is_ok_and(|value| value.is_object())
}

#[tauri::command]
pub(crate) async fn take_pending_action_import() -> Result<Option<ActionRequest>, UserError> {
    let Some(open) = take_pending() else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || request_of(open))
        .await
        .map_err(|error| error.to_string())?
        .map(Some)
}

#[tauri::command]
pub(crate) fn save_action_file(file_name: String, content: String) -> Result<String, UserError> {
    if !is_export_name(&file_name) {
        return Err(UserError::new("actionFile.badName", "Not a .fuyuaction file name."));
    }
    if !is_export_content(&content) {
        return Err(UserError::new("actionFile.badContent", "Not an action file."));
    }
    let dir = crate::system::downloads_dir().ok_or_else(|| UserError::new("file.noDownloads", "The Downloads folder was not found."))?;
    std::fs::create_dir_all(&dir).map_err(|error| {
        UserError::new("file.create", format!("Could not create {}.", dir.display()))
            .arg("path", dir.display().to_string())
            .detail(error)
    })?;
    crate::system::settings_backup::write_new_file(&dir, &file_name, &content).map(|path| path.to_string_lossy().to_string())
}

#[cfg(test)]
#[path = "action_link_tests.rs"]
mod tests;
