use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    island::{self, entry, lifecycle},
    plugin_kernel::notifications,
    tray_visibility,
};

pub(crate) const FILE_NAME: &str = "desktop-forms.json";
const CHANGED_EVENT: &str = "desktop-forms-changed";

static ISLAND: Mutex<Option<bool>> = Mutex::new(None);
static SWITCHING: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Saved {
    island: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopForms {
    island: bool,
    notifications_allowed: bool,
}

fn parse(text: &str) -> bool {
    serde_json::from_str::<Saved>(text).map(|saved| saved.island).unwrap_or(true)
}

fn file_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    crate::home_dir::fuyu_home(app.path())
        .map(|dir| dir.join(FILE_NAME))
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))
}

pub(crate) fn island_on(app: &AppHandle) -> bool {
    *ISLAND.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(|| {
        file_path(app).ok().and_then(|path| std::fs::read_to_string(path).ok()).is_none_or(|text| parse(&text))
    })
}

fn save(app: &AppHandle, island: bool) -> Result<(), String> {
    let path = file_path(app)?;
    let json = serde_json::to_string(&Saved { island }).map_err(|error| error.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    fuyu_base::fs_write::replace_file_durably(&path, json.as_bytes()).map_err(|error| error.to_string())
}

pub(crate) fn switch_island(app: &AppHandle, on: bool) -> Result<(), String> {
    let _switching = SWITCHING.lock().unwrap_or_else(PoisonError::into_inner);
    save(app, on)?;
    *ISLAND.lock().unwrap_or_else(PoisonError::into_inner) = Some(on);
    tray_visibility::refresh(app);
    let _ = app.emit(CHANGED_EVENT, Saved { island: on });
    if !on {
        return lifecycle::close(app);
    }
    lifecycle::keep();
    if entry::is_open(app) {
        return island::show_island_without_focus(app);
    }
    lifecycle::open(app).map(|_| ())
}

pub(crate) fn bring_island_back(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("island-back".into()).spawn(move || {
        if let Err(error) = switch_island(&app, true) {
            eprintln!("could not bring the island back: {error}");
        }
    });
    if let Err(error) = spawned {
        eprintln!("could not bring the island back: {error}");
    }
}

async fn off_the_main_thread<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(run).await.map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn get_desktop_forms(app: AppHandle) -> Result<DesktopForms, String> {
    off_the_main_thread(move || DesktopForms { island: island_on(&app), notifications_allowed: notifications::allowed_by_system() }).await
}

#[tauri::command]
pub async fn set_island_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    off_the_main_thread(move || switch_island(&app, enabled)).await?
}

#[tauri::command]
pub async fn request_notification_access() -> Result<bool, String> {
    off_the_main_thread(notifications::ask_the_system).await?
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::desktop_forms::get_desktop_forms,
            crate::desktop_forms::set_island_enabled,
            crate::desktop_forms::request_notification_access,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::{parse, Saved};

    #[test]
    fn the_island_stays_unless_the_file_clearly_turns_it_off() {
        assert!(!parse(r#"{"island":false}"#));
        assert!(!parse(&serde_json::to_string(&Saved { island: false }).unwrap()));
        for text in [r#"{"island":true}"#, "", "not json", r#"{"island":"no"}"#, "{}"] {
            assert!(parse(text), "{text}");
        }
    }
}
