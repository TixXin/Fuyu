use std::sync::Mutex;
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

pub use fuyu_kernel::system::foreground_app::{ForegroundApp, RecentApp};
use fuyu_kernel::system::foreground_app::{file_name, remember, stem, update_same_window, FOREGROUND_APP_CHANGED_EVENT};

struct Tracker {
    front: Option<isize>,
    current: Option<ForegroundApp>,
    recent: Vec<RecentApp>,
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker { front: None, current: None, recent: Vec::new() });

#[cfg(target_os = "macos")]
static WATCH_MAXIMIZED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "macos")]
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WindowTuckSettings {
    maximized_auto_tuck: bool,
}

#[cfg(target_os = "macos")]
impl crate::kernel::settings::Stored for WindowTuckSettings {
    const KEY: &'static str = <crate::kernel::background::BackgroundSettings as crate::kernel::settings::Stored>::KEY;
}

pub(super) fn refresh_settings() {
    #[cfg(target_os = "macos")]
    {
        let settings = crate::kernel::settings();
        let watch = settings.read::<WindowTuckSettings>().maximized_auto_tuck
            || settings.read::<crate::kernel::background::BackgroundSettings>().tells_filled_windows_apart();
        WATCH_MAXIMIZED.store(watch, Ordering::Relaxed);
    }
}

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
    crate::island::main_window(app)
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
    let maximized =
        WATCH_MAXIMIZED.load(Ordering::Relaxed) && crate::macos::fullscreen::front_window_is_maximized(i64::from(pid));
    FrontWindow::Other(Front { key: pid as isize, pid, maximized })
}

#[cfg(target_os = "macos")]
fn on_island_monitor(app: &AppHandle) -> bool {
    let Some(display) = crate::macos::fullscreen::display_of_front_window() else {
        return true;
    };
    super::fullscreen::island_on_display(app, display)
}

#[cfg(target_os = "macos")]
fn display_name(pid: u32, _path: &str) -> Option<String> {
    crate::macos::apps::display_name(i32::try_from(pid).ok()?)
}

fn identify(pid: u32) -> Option<(String, String, bool)> {
    let path = crate::platform::process::image_path(pid)?;
    let process = file_name(&path)?;
    let name = display_name(pid, &path).unwrap_or_else(|| stem(&process));
    let is_browser = super::browsers::is_browser(&path, &process);
    Some((process, name, is_browser))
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
                let _ = crate::island::entry::tell(app, FOREGROUND_APP_CHANGED_EVENT, Option::<ForegroundApp>::None);
                crate::kernel::shell::world_changed();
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
        let _ = crate::island::entry::tell(app, FOREGROUND_APP_CHANGED_EVENT, updated);
        crate::kernel::shell::world_changed();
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
        let _ = crate::island::entry::tell(app, FOREGROUND_APP_CHANGED_EVENT, current);
        crate::kernel::shell::world_changed();
    }
}

pub(super) fn clear_current() -> bool {
    let mut tracker = TRACKER.lock().unwrap_or_else(|poison| poison.into_inner());
    tracker.front = None;
    tracker.current.take().is_some()
}

#[tauri::command]
pub fn get_foreground_app() -> Option<ForegroundApp> {
    TRACKER.lock().unwrap_or_else(|poison| poison.into_inner()).current.clone()
}

#[tauri::command]
pub fn get_recent_foreground_apps() -> Vec<RecentApp> {
    TRACKER.lock().unwrap_or_else(|poison| poison.into_inner()).recent.clone()
}

#[tauri::command]
pub async fn get_running_apps() -> Vec<RecentApp> {
    tauri::async_runtime::spawn_blocking(running_apps).await.unwrap_or_default()
}

#[cfg(windows)]
fn running_apps() -> Vec<RecentApp> {
    use crate::win32::window;

    let mut processes = vec![std::process::id()];
    let _ = window::for_each_top_level_window(|handle| {
        let process = window::process_id(handle);
        if process != 0 && !processes.contains(&process) && window::is_program_window(handle) {
            processes.push(process);
        }
    });
    let apps = processes.into_iter().skip(1).filter_map(identify).map(|(process, name, _)| RecentApp { process, name });
    fuyu_kernel::system::foreground_app::running(apps)
}

#[cfg(not(windows))]
fn running_apps() -> Vec<RecentApp> {
    Vec::new()
}
