use serde::Serialize;
use std::{sync::Mutex, thread, time::Duration};
use tauri::AppHandle;

#[cfg(windows)]
use crate::win32;
use crate::island;

pub(crate) const FOREGROUND_FULLSCREEN_CHANGED_EVENT: &str = "foreground-fullscreen-changed";

const POLL_INTERVAL: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundFullscreen {
    active: bool,
    on_island_monitor: bool,
}

impl ForegroundFullscreen {
    pub(crate) fn active(&self) -> bool {
        self.active
    }

    #[cfg(windows)]
    pub(crate) fn covers_island(&self) -> bool {
        self.active && self.on_island_monitor
    }
}

static STATE: Mutex<ForegroundFullscreen> = Mutex::new(ForegroundFullscreen {
    active: false,
    on_island_monitor: false,
});

#[cfg(windows)]
fn read(app: &AppHandle, cached: &mut Option<(u64, windows::Win32::Foundation::HWND)>) -> ForegroundFullscreen {
    let active = win32::notification_state::fullscreen_app_in_front();
    let on_island_monitor = active && {
        let generation = island::lifecycle::generation();
        if cached.is_none_or(|(of, _)| of != generation) {
            *cached = island::main_window(app).ok().and_then(|window| window.hwnd().ok()).map(|hwnd| (generation, hwnd));
        }
        cached.is_none_or(|(_, island)| {
            win32::window::share_monitor(win32::window::foreground_window(), island)
        })
    };
    ForegroundFullscreen { active, on_island_monitor }
}

#[cfg(windows)]
fn own_cover_in_front() -> bool {
    let front = win32::window::foreground_window();
    win32::window::process_id(front) == std::process::id() && win32::window::covers_its_monitor(front)
}

#[cfg(not(windows))]
fn own_cover_in_front() -> bool {
    false
}

#[cfg(target_os = "macos")]
pub(crate) fn island_anchor(app: &AppHandle) -> Option<(f64, f64)> {
    if let Some(frame) = island::passthrough::cached_main_window_frame() {
        return Some((frame.left + frame.width / 2.0, frame.top + 1.0));
    }
    let window = island::main_window(app).ok()?;
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?.to_logical::<f64>(scale);
    let size = window.outer_size().ok()?.to_logical::<f64>(scale);
    Some((position.x + size.width / 2.0, position.y + 1.0))
}

#[cfg(target_os = "macos")]
fn read(app: &AppHandle) -> ForegroundFullscreen {
    let Some(display) = crate::macos::fullscreen::fullscreen_display_in_front() else {
        return ForegroundFullscreen::default();
    };
    let on_island_monitor = island_anchor(app).is_none_or(|(x, y)| display.contains(x, y));
    ForegroundFullscreen { active: true, on_island_monitor }
}

pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    let _ = thread::Builder::new().name("foreground-fullscreen".into()).spawn(move || {
        #[cfg(windows)]
        let mut cached = None;
        loop {
            let next = if own_cover_in_front() {
                get_foreground_fullscreen()
            } else {
                #[cfg(windows)]
                {
                    read(&app, &mut cached)
                }
                #[cfg(not(windows))]
                {
                    read(&app)
                }
            };
            let changed = {
                let mut state = STATE.lock().unwrap_or_else(|poison| poison.into_inner());
                std::mem::replace(&mut *state, next) != next
            };
            if changed {
                let _ = crate::island::entry::tell(&app, FOREGROUND_FULLSCREEN_CHANGED_EVENT, next);
                crate::kernel::shell::world_changed();
            }
            super::foreground_app::poll(&app);
            #[cfg(windows)]
            island::topmost_guard::check(&app, next.covers_island());
            thread::sleep(POLL_INTERVAL);
        }
    });
}

#[tauri::command]
pub fn get_foreground_fullscreen() -> ForegroundFullscreen {
    *STATE.lock().unwrap_or_else(|poison| poison.into_inner())
}
