#![cfg_attr(not(windows), allow(dead_code))]

mod ledger;
mod plan;
mod registry;
mod shell_open;
#[cfg(test)]
mod tests;

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::user_error::UserError;
use plan::SyncRequest;
use shell_open::ShellOpenBatch;

pub(crate) const SHELL_FILES_EVENT: &str = "shell-files-open";
const COLD_START_DELAY: Duration = Duration::from_millis(1500);
const COALESCE_WINDOW: Duration = Duration::from_millis(450);
static OPEN_GENERATION: AtomicU64 = AtomicU64::new(0);
#[cfg(target_os = "macos")]
const COLD_START_WINDOW: Duration = Duration::from_secs(5);
#[cfg(target_os = "macos")]
static STARTED_AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
        crate::webview_memory::wake(&app, crate::island::WINDOW_LABEL);
        if let Err(error) = app.emit_to(crate::island::WINDOW_LABEL, SHELL_FILES_EVENT, ()) {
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
    let report = registry::reconcile(&mut registry::Hkcu, &path, &exe.to_string_lossy(), request)
        .map_err(|error| UserError::new("shellIntegration.apply", "Could not update the system menus.").detail(error))?;
    Ok(ShellIntegrationStatus { supported: true, active: !report.extensions.is_empty(), extensions: report.extensions })
}

#[cfg(not(windows))]
fn apply(_request: &SyncRequest) -> Result<ShellIntegrationStatus, UserError> {
    Ok(status_of(None))
}

pub(crate) fn cleanup_for_uninstall(fuyu_home: &std::path::Path) {
    #[cfg(windows)]
    {
        let _ = registry::remove_all(&mut registry::Hkcu, &ledger::path_in(fuyu_home));
    }
    #[cfg(not(windows))]
    {
        let _ = fuyu_home;
    }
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
