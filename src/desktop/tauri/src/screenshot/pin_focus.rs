use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager};

use crate::macos::apps;

static BEFORE: Mutex<Option<i32>> = Mutex::new(None);

fn before() -> std::sync::MutexGuard<'static, Option<i32>> {
    BEFORE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_own(pid: i32) -> bool {
    u32::try_from(pid).ok() == Some(std::process::id())
}

pub(super) fn remember() {
    if let Some(pid) = apps::frontmost_pid().filter(|pid| !is_own(*pid)) {
        *before() = Some(pid);
    }
}

pub(super) fn should_give_back(front_is_own: bool, settings_open: bool) -> bool {
    front_is_own && !settings_open
}

pub(super) fn give_back(app: &AppHandle, other_pins: bool) {
    if other_pins {
        return;
    }
    let Some(pid) = before().take() else {
        return;
    };
    let settings_open = app.get_webview_window(crate::settings_window::WINDOW_LABEL).is_some_and(|window| window.is_visible().unwrap_or(false));
    let front_is_own = apps::frontmost_pid().is_some_and(is_own);
    if should_give_back(front_is_own, settings_open) {
        apps::activate_main_window(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::should_give_back;

    #[test]
    fn the_front_goes_back_only_while_fuyu_holds_it_and_the_settings_window_is_closed() {
        assert!(should_give_back(true, false));
        assert!(!should_give_back(true, true), "the settings window is open");
        assert!(!should_give_back(false, false), "the user already moved to another app");
    }
}
