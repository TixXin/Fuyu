use std::{
    ffi::{OsStr, OsString},
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use super::{cli, format};
use crate::plugin_kernel::market_link;
use crate::user_error::UserError;

pub(crate) const PROFILE_OPEN_EVENT: &str = "profile-open-requested";
const SETTINGS_SECTION: &str = "general";
const COLD_START_DELAY: Duration = Duration::from_millis(1500);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProfileOpen {
    File(PathBuf),
    Url(String),
    Install(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PendingProfile {
    pub(crate) source: &'static str,
    pub(crate) label: String,
    pub(crate) profile: Value,
}

static PENDING: Mutex<Option<ProfileOpen>> = Mutex::new(None);

pub(crate) fn find_in_args<I, S>(args: I, cwd: Option<&Path>) -> Option<ProfileOpen>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<OsString> = args.into_iter().map(|arg| arg.as_ref().to_os_string()).collect();
    match cli::parse(&args, cwd)? {
        Ok(cli::Command::Hand(request)) => Some(request),
        _ => None,
    }
}

pub(crate) fn store_pending(request: ProfileOpen) {
    *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = Some(request);
}

fn take_pending() -> Option<ProfileOpen> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub(crate) fn open(app: &AppHandle, request: ProfileOpen, cold_start: bool) {
    if let ProfileOpen::Install(name) = request {
        market_link::open(app, name, cold_start);
        return;
    }
    store_pending(request);
    let app = app.clone();
    let spawned = thread::Builder::new().name("profile-open".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        market_link::reveal_settings(&app, SETTINGS_SECTION, PROFILE_OPEN_EVENT);
    });
    if let Err(error) = spawned {
        eprintln!("could not open a profile: {error}");
    }
}

pub(crate) fn read_file(path: &Path) -> Result<String, UserError> {
    let read_error = |error: std::io::Error| UserError::new("file.read", format!("Could not read {}.", path.display())).arg("path", path.display().to_string()).detail(error);
    let file = std::fs::File::open(path).map_err(read_error)?;
    let mut bytes = Vec::new();
    file.take(format::MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(read_error)?;
    if bytes.len() > format::MAX_BYTES {
        return Err(UserError::new("profile.tooLarge", "The profile is larger than 1 MB."));
    }
    String::from_utf8(bytes).map_err(|_| UserError::new("profile.notJson", "The profile is not valid JSON."))
}

async fn download(url: &str) -> Result<String, UserError> {
    let failed = |detail: String| UserError::new("profile.download", "Could not download the profile.").arg("url", url.to_owned()).detail(detail);
    let client = crate::system::download_mirrors::client(concat!("Fuyu/", env!("CARGO_PKG_VERSION")), DOWNLOAD_TIMEOUT).map_err(failed)?;
    let mut response = client.get(url).send().await.map_err(|error| failed(error.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(failed(format!("HTTP {}", response.status().as_u16())));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| failed(error.without_url().to_string()))? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > format::MAX_BYTES {
            return Err(UserError::new("profile.tooLarge", "The profile is larger than 1 MB."));
        }
    }
    String::from_utf8(bytes).map_err(|_| UserError::new("profile.notJson", "The profile is not valid JSON."))
}

pub(crate) async fn take() -> Result<Option<PendingProfile>, UserError> {
    let Some(request) = take_pending() else {
        return Ok(None);
    };
    let (source, label, text) = match request {
        ProfileOpen::File(path) => {
            let label = path.display().to_string();
            let text = tauri::async_runtime::spawn_blocking(move || read_file(&path)).await.map_err(|error| UserError::new("internal", "Could not read the profile.").detail(error))??;
            ("file", label, text)
        }
        ProfileOpen::Url(url) => {
            let text = download(&url).await?;
            ("url", url, text)
        }
        ProfileOpen::Install(_) => return Ok(None),
    };
    Ok(Some(PendingProfile { source, label, profile: format::parse(&text)? }))
}
