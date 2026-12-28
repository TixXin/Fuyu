#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod hkcu;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
    thread,
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use tauri::AppHandle;

use crate::user_error::UserError;
use fuyu_kernel::shell_integration::{ledger, menu_label_for, parse_enabled, plan::SyncRequest, shell_open, shell_open::ShellOpenBatch};
#[cfg(windows)]
use fuyu_kernel::shell_integration::{json_offer, registry};

pub(crate) use fuyu_kernel::settings::SHELL_INTEGRATION_KEY;
pub(crate) const SHELL_FILES_EVENT: &str = "shell-files-open";
const COLD_START_DELAY: Duration = Duration::from_millis(1500);
const COALESCE_WINDOW: Duration = Duration::from_millis(450);
static OPEN_GENERATION: AtomicU64 = AtomicU64::new(0);
static LAST_EXTENSIONS: Mutex<Option<Vec<String>>> = Mutex::new(None);
#[cfg(target_os = "macos")]
const COLD_START_WINDOW: Duration = Duration::from_secs(5);
#[cfg(target_os = "macos")]
static STARTED_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ShellIntegrationStatus {
    supported: bool,
    active: bool,
    extensions: Vec<String>,
}

pub(crate) fn mark_started() {
    #[cfg(target_os = "macos")]
    {
        let _ = STARTED_AT.get_or_init(std::time::Instant::now);
    }
}

pub(crate) fn find_in_args<I, S>(args: I, cwd: Option<&std::path::Path>) -> Option<ShellOpenBatch>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    shell_open::parse(args, cwd)
}

pub(crate) fn open(app: &AppHandle, batch: ShellOpenBatch, cold_start: bool) {
    shell_open::store(batch);
    let generation = OPEN_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let spawned = thread::Builder::new().name("shell-files-open".into()).spawn(move || {
        if cold_start {
            thread::sleep(COLD_START_DELAY);
        }
        thread::sleep(COALESCE_WINDOW);
        if OPEN_GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Err(error) = crate::island::entry::open(&app, crate::island::entry::Reveal::AsIs, SHELL_FILES_EVENT, ()) {
            eprintln!("failed to hand files opened from the system to the island: {error}");
        }
    });
    if let Err(error) = spawned {
        eprintln!("could not hand files opened from the system to the island: {error}");
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn open_opened_urls(app: &AppHandle, urls: &[tauri::Url]) -> Vec<tauri::Url> {
    let (batch, rest) = shell_open::split_opened_urls(urls);
    if let Some(batch) = batch {
        let cold_start = STARTED_AT.get().is_some_and(|at| at.elapsed() < COLD_START_WINDOW);
        open(app, batch, cold_start);
    }
    rest
}

fn ledger_path() -> Option<PathBuf> {
    crate::home_dir::current().map(ledger::path_in)
}

fn status_of(path: Option<&std::path::Path>) -> ShellIntegrationStatus {
    let old = path.map(ledger::load).unwrap_or_default();
    ShellIntegrationStatus { supported: cfg!(windows), active: !old.is_empty(), extensions: old.extensions }
}

#[cfg(windows)]
fn apply(request: &SyncRequest) -> Result<ShellIntegrationStatus, UserError> {
    let path = ledger_path().ok_or_else(|| UserError::new("shellIntegration.save", "Could not find the Fuyu data folder."))?;
    if crate::dev_lane::lane().is_some() && request.enabled {
        return Ok(status_of(Some(&path)));
    }
    let exe = std::env::current_exe().map_err(|error| UserError::new("shellIntegration.apply", "Could not update the system menus.").detail(error))?;
    let report = registry::reconcile(&mut hkcu::Hkcu, &path, &exe.to_string_lossy(), request)
        .map_err(|error| UserError::new("shellIntegration.apply", "Could not update the system menus.").detail(error))?;
    if report.withdrawn {
        crate::win32::shell_registry::announce_file_types_changed();
    }
    Ok(ShellIntegrationStatus { supported: true, active: !report.extensions.is_empty(), extensions: report.extensions })
}

#[cfg(not(windows))]
fn apply(_request: &SyncRequest) -> Result<ShellIntegrationStatus, UserError> {
    Ok(status_of(None))
}

pub(crate) fn withdraw_json_offer() {
    #[cfg(windows)]
    {
        if crate::dev_lane::lane().is_some() {
            return;
        }
        match json_offer::withdraw(&mut hkcu::Hkcu) {
            Ok(true) => crate::win32::shell_registry::announce_file_types_changed(),
            Ok(false) => {}
            Err(error) => eprintln!("could not take Fuyu off the programs offered for .json files: {error}"),
        }
    }
}

pub(crate) fn cleanup_for_uninstall(fuyu_home: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = json_offer::remove(&mut hkcu::Hkcu);
        let _ = registry::remove_all(&mut hkcu::Hkcu, &ledger::path_in(fuyu_home));
    }
    #[cfg(not(windows))]
    {
        let _ = fuyu_home;
    }
}

pub(crate) fn sync_from_settings() {
    let Some(extensions) = LAST_EXTENSIONS.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
        return;
    };
    let enabled = parse_enabled(crate::kernel::settings().text(SHELL_INTEGRATION_KEY));
    let request = SyncRequest {
        enabled,
        extensions,
        menu_label: menu_label_for(crate::kernel::locale()).to_owned(),
    };
    let _ = thread::Builder::new().name("shell-integration-sync".into()).spawn(move || {
        if let Err(error) = apply(&request) {
            eprintln!("could not sync shell integration: {error}");
        }
    });
}

#[host_service("shellIntegration.sync")]
fn host_sync_shell_integration(extensions: Vec<String>) -> Result<ShellIntegrationStatus, ServeError> {
    *LAST_EXTENSIONS.lock().unwrap_or_else(PoisonError::into_inner) = Some(extensions.clone());
    let enabled = parse_enabled(crate::kernel::settings().text(SHELL_INTEGRATION_KEY));
    let request = SyncRequest {
        enabled,
        extensions,
        menu_label: menu_label_for(crate::kernel::locale()).to_owned(),
    };
    apply(&request).map_err(|error| ServeError::new("failed", error.to_string()))
}

#[tauri::command]
pub(crate) async fn shell_integration_sync(request: SyncRequest) -> Result<ShellIntegrationStatus, UserError> {
    tauri::async_runtime::spawn_blocking(move || apply(&request))
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub(crate) fn shell_integration_status() -> ShellIntegrationStatus {
    status_of(ledger_path().as_deref())
}

#[tauri::command]
pub(crate) fn take_pending_shell_files() -> Vec<ShellOpenBatch> {
    shell_open::take()
}

#[tauri::command]
pub(crate) fn classify_shell_paths(paths: Vec<String>) -> shell_open::ClassifiedPaths {
    shell_open::classify_dropped(&paths)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::shell_integration::shell_integration_sync,
            crate::shell_integration::shell_integration_status,
            crate::shell_integration::take_pending_shell_files,
            crate::shell_integration::classify_shell_paths,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
