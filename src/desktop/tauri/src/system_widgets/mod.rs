pub(crate) mod memory_apps;

use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use fuyu_kernel::locale::Locale;
use fuyu_kernel::system_widgets::{
    apps::{self, Refusal},
    launch,
    network_apps::{self, NetworkApps},
};
pub use fuyu_kernel::system_widgets::{read_stats, SystemStats};

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::user_error::UserError;

static ASKING: AtomicBool = AtomicBool::new(false);

fn refused(refusal: Refusal, path: &str) -> UserError {
    let error = match refusal {
        Refusal::NotApp => UserError::new("quickLaunch.notApp", "This isn't an app that can be opened."),
        Refusal::Network => UserError::new("quickLaunch.network", "This program is on a network share; only you can open it, from the quick launch widget."),
        Refusal::TempFolder => UserError::new("quickLaunch.tempFolder", "This program is in the temporary folder, where anything can leave files; move it to a folder of its own first."),
    };
    error.arg("path", path)
}

fn network_apps_of(app: &AppHandle) -> Result<NetworkApps, UserError> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| UserError::new("quickLaunch.failed", "Could not open the program.").detail(error))?;
    Ok(NetworkApps::at(home.join(network_apps::FILE_NAME)))
}

fn ask_about_network_app(app: &AppHandle, path: &str) -> bool {
    if ASKING.swap(true, Ordering::SeqCst) {
        return false;
    }
    let text = network_apps::question(fuyu_kernel::settings::global_reader().locale() == Locale::Chinese, path);
    let agreed = app
        .dialog()
        .message(text.body)
        .title(text.title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(text.open.to_owned(), text.cancel.to_owned()))
        .blocking_show();
    ASKING.store(false, Ordering::SeqCst);
    agreed
}

fn open_picked_app(app: &AppHandle, path: &str) -> Result<(), UserError> {
    match apps::check(path) {
        Ok(()) => {}
        Err(Refusal::Network) => {
            let known = network_apps_of(app)?;
            if !known.allowed(path) {
                if !ask_about_network_app(app, path) {
                    return Ok(());
                }
                if let Err(error) = known.allow(path) {
                    eprintln!("[quick-launch] could not remember the network program: {error}");
                }
            }
            if !apps::is_there(Path::new(path)) {
                return Err(refused(Refusal::NotApp, path));
            }
        }
        Err(refusal) => return Err(refused(refusal, path)),
    }
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|error| UserError::new("quickLaunch.failed", "Could not open the program.").detail(error.to_string()))
}

async fn in_background<T: Send + 'static>(work: impl FnOnce() -> Result<T, UserError> + Send + 'static) -> Result<T, UserError> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn get_system_stats() -> serde_json::Value {
    crate::kernel::system_table::call("get_system_stats")
}

pub(crate) fn launch_quick_target(target: &str) -> Result<(), String> {
    if !launch::is_target(target) {
        return Err(format!("Unknown quick launch item: {target}"));
    }
    launch::launch(target)
}

pub(crate) fn launch_app_by_path(path: &str) -> Result<(), String> {
    apps::check(path).map_err(|refusal| format!("{} ({path})", refused(refusal, path)))?;
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn launch_quick_app(target: String) -> Result<(), UserError> {
    if !launch::is_target(&target) {
        return Err(UserError::new("quickLaunch.target", "Unknown quick launch item.").arg("target", target));
    }
    launch::launch(&target).map_err(|error| UserError::new("quickLaunch.failed", "Could not open the program.").detail(error))
}

#[tauri::command]
pub async fn quick_app_info(app: AppHandle, path: String) -> Result<apps::QuickAppInfo, UserError> {
    in_background(move || {
        let allowed = network_apps_of(&app).is_ok_and(|known| known.allowed(&path));
        apps::info(&path, allowed).map_err(|refusal| refused(refusal, &path))
    })
    .await
}

#[tauri::command]
pub async fn launch_quick_app_path(app: AppHandle, path: String) -> Result<(), UserError> {
    in_background(move || open_picked_app(&app, &path)).await
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::system_widgets::get_system_stats,
            crate::system_widgets::launch_quick_app,
            crate::system_widgets::quick_app_info,
            crate::system_widgets::launch_quick_app_path,
            crate::system_widgets::memory_apps::get_top_memory_apps,
            crate::system_widgets::memory_apps::trim_memory_apps,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
