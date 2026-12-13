use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

use crate::island;

pub(crate) const FOREGROUND_APP_CHANGED_EVENT: &str = "foreground-app-changed";

const RECENT_LIMIT: usize = 12;
const SHELL_PROCESSES: [&str; 8] = [
    "explorer.exe",
    "searchhost.exe",
    "searchapp.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "textinputhost.exe",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundApp {
    process: String,
    name: String,
    on_island_monitor: bool,
    maximized: bool,
    is_browser: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentApp {
    process: String,
    name: String,
}

struct Tracker {
    front: Option<isize>,
    current: Option<ForegroundApp>,
    recent: Vec<RecentApp>,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { front: None, current: None, recent: Vec::new() });

struct Front {
    key: isize,
    pid: u32,
    maximized: bool,
}

enum FrontWindow {
    Own,
    None,
    Other(Front),
}

#[cfg(windows)]
fn front() -> FrontWindow {
    let window = crate::win32::window::foreground_window();
    let pid = crate::win32::window::process_id(window);
    if pid == 0 {
        return FrontWindow::None;
    }
    if pid == std::process::id() {
        return FrontWindow::Own;
    }
    let maximized = !crate::win32::window::is_minimized(window) && crate::win32::window::is_maximized(window);
    FrontWindow::Other(Front { key: window.0 as isize, pid, maximized })
}

#[cfg(windows)]
fn on_island_monitor(app: &AppHandle) -> bool {
    island::main_window(app)
        .and_then(|window| window.hwnd().map_err(|error| error.to_string()))
        .map_or(true, |island| crate::win32::window::share_monitor(crate::win32::window::foreground_window(), island))
}

#[cfg(windows)]
fn display_name(_pid: u32, path: &str) -> Option<String> {
    crate::win32::file_version::description(path)
}

#[cfg(target_os = "macos")]
fn front() -> FrontWindow {
    let Some(pid) = crate::macos::apps::frontmost_pid().and_then(|pid| u32::try_from(pid).ok()) else {
        return FrontWindow::None;
    };
    if pid == std::process::id() {
        return FrontWindow::Own;
    }
    FrontWindow::Other(Front { key: pid as isize, pid, maximized: false })
}

#[cfg(target_os = "macos")]
fn on_island_monitor(app: &AppHandle) -> bool {
    let Some(display) = crate::macos::fullscreen::display_of_front_window() else {
        return true;
    };
    super::fullscreen::island_anchor(app).is_none_or(|(x, y)| display.contains(x, y))
}

#[cfg(target_os = "macos")]
fn display_name(pid: u32, _path: &str) -> Option<String> {
    crate::macos::apps::display_name(i32::try_from(pid).ok()?)
}

fn file_name(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn stem(process: &str) -> String {
    let lower = process.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        process[..process.len() - 4].to_string()
    } else {
        process.to_string()
    }
}

fn identify(pid: u32) -> Option<(String, String, bool)> {
    let path = crate::platform::process::image_path(pid)?;
    let process = file_name(&path)?;
    let name = display_name(pid, &path).unwrap_or_else(|| stem(&process));
    let is_browser = super::browsers::is_browser(&path, &process);
    Some((process, name, is_browser))
}

fn is_shell(process: &str) -> bool {
    SHELL_PROCESSES.iter().any(|shell| shell.eq_ignore_ascii_case(process))
}

fn remember(recent: &mut Vec<RecentApp>, app: RecentApp) {
    if is_shell(&app.process) {
        return;
    }
    recent.retain(|item| !item.process.eq_ignore_ascii_case(&app.process));
    recent.insert(0, app);
    recent.truncate(RECENT_LIMIT);
}

fn update_same_window(current: &mut Option<ForegroundApp>, maximized: bool, on_island_monitor: bool) -> bool {
    let Some(app) = current.as_mut() else {
        return false;
    };
    if app.maximized == maximized && app.on_island_monitor == on_island_monitor {
        return false;
    }
    app.maximized = maximized;
    app.on_island_monitor = on_island_monitor;
    true
}

pub(crate) fn poll(app: &AppHandle) {
    let next = match front() {
        FrontWindow::Own => return,
        FrontWindow::None => {
            let changed = {
                let mut tracker = TRACKER.lock().unwrap_or_else(|poison| poison.into_inner());
                tracker.front = None;
                tracker.current.take().is_some()
            };
            if changed {
                let _ = app.emit_to(island::WINDOW_LABEL, FOREGROUND_APP_CHANGED_EVENT, Option::<ForegroundApp>::None);
                crate::kernel::outlet::refresh();
            }
            return;
        }
        FrontWindow::Other(next) => next,
    };
    let same_front = {
        let tracker = TRACKER.lock().unwrap_or_else(|poison| poison.into_inner());
        tracker.front == Some(next.key)
    };
    if same_front {
        let monitor = on_island_monitor(app);
        let updated = {
            let mut tracker = TRACKER.lock().unwrap_or_else(|poison| poison.into_inner());
            if tracker.front != Some(next.key) {
                return;
            }
            if !update_same_window(&mut tracker.current, next.maximized, monitor) {
                return;
            }
            tracker.current.clone()
        };
        let _ = app.emit_to(island::WINDOW_LABEL, FOREGROUND_APP_CHANGED_EVENT, updated);
        return;
    }
    let current = identify(next.pid).map(|(process, name, is_browser)| ForegroundApp {
        process,
        name,
        on_island_monitor: on_island_monitor(app),
        maximized: next.maximized,
        is_browser,
    });
    let changed = {
        let mut tracker = TRACKER.lock().unwrap_or_else(|poison| poison.into_inner());
        tracker.front = Some(next.key);
        if let Some(found) = &current {
            remember(&mut tracker.recent, RecentApp { process: found.process.clone(), name: found.name.clone() });
        }
        std::mem::replace(&mut tracker.current, current.clone()) != current
    };
    if changed {
        let _ = app.emit_to(island::WINDOW_LABEL, FOREGROUND_APP_CHANGED_EVENT, current);
        crate::kernel::outlet::refresh();
    }
}

pub(crate) fn front_process() -> Option<String> {
    TRACKER.lock().unwrap_or_else(|poison| poison.into_inner()).current.as_ref().map(|app| app.process.clone())
}

#[tauri::command]
pub fn get_foreground_app() -> Option<ForegroundApp> {
    TRACKER.lock().unwrap_or_else(|poison| poison.into_inner()).current.clone()
}

#[tauri::command]
pub fn get_recent_foreground_apps() -> Vec<RecentApp> {
    TRACKER.lock().unwrap_or_else(|poison| poison.into_inner()).recent.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(process: &str) -> RecentApp {
        RecentApp { process: process.to_string(), name: stem(process) }
    }

    #[test]
    fn recent_apps_keep_the_latest_first_once_each_and_skip_the_shell() {
        let mut list = Vec::new();
        remember(&mut list, recent("Steam.exe"));
        remember(&mut list, recent("cs2.exe"));
        remember(&mut list, recent("steam.exe"));
        remember(&mut list, recent("explorer.exe"));
        assert_eq!(list.iter().map(|item| item.process.as_str()).collect::<Vec<_>>(), ["steam.exe", "cs2.exe"]);
        for index in 0..20 {
            remember(&mut list, recent(&format!("app{index}.exe")));
        }
        assert_eq!(list.len(), RECENT_LIMIT);
        assert_eq!(list[0].process, "app19.exe");
    }

    #[test]
    fn names_come_from_the_file_name_without_exe() {
        assert_eq!(file_name("C:\\Games\\VALORANT\\Valorant-Win64-Shipping.exe").as_deref(), Some("Valorant-Win64-Shipping.exe"));
        assert_eq!(file_name("/Applications/Steam.app/Contents/MacOS/steam_osx").as_deref(), Some("steam_osx"));
        assert_eq!(stem("Valorant-Win64-Shipping.EXE"), "Valorant-Win64-Shipping");
        assert_eq!(stem("Steam"), "Steam");
    }

    #[test]
    fn same_window_updates_only_when_maximized_or_monitor_changes() {
        let mut current = Some(ForegroundApp {
            process: "chrome.exe".to_string(),
            name: "Google Chrome".to_string(),
            on_island_monitor: true,
            maximized: false,
            is_browser: true,
        });
        assert!(!update_same_window(&mut current, false, true));
        assert!(update_same_window(&mut current, true, true));
        assert_eq!(current.as_ref().map(|app| app.maximized), Some(true));
        assert!(update_same_window(&mut current, true, false));
        assert_eq!(current.as_ref().map(|app| app.on_island_monitor), Some(false));
        let mut empty = None;
        assert!(!update_same_window(&mut empty, true, true));
    }
}
