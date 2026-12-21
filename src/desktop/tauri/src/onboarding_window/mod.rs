#[cfg_attr(not(windows), path = "card_layer_unsupported.rs")]
mod card_layer;
pub(crate) mod overlay;

use std::{thread, time::Duration};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const WINDOW_LABEL: &str = "onboarding";

const SHOW_FALLBACK_DELAY: Duration = Duration::from_secs(2);
const DESKTOP_CLEAR_DELAY: Duration = Duration::from_millis(350);

#[cfg(target_os = "macos")]
static PREVIOUS_FRONTMOST_PID: std::sync::Mutex<Option<i32>> = std::sync::Mutex::new(None);

#[cfg(target_os = "macos")]
fn remember_external_frontmost_app() {
    let own = i32::try_from(std::process::id()).ok();
    if let Some(pid) = crate::macos::apps::frontmost_pid().filter(|pid| Some(*pid) != own) {
        *PREVIOUS_FRONTMOST_PID
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(pid);
    }
}

#[cfg(target_os = "macos")]
fn take_remembered_frontmost_app() -> Option<i32> {
    PREVIOUS_FRONTMOST_PID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OnboardingClosePlan {
    unhide_apps: bool,
    focus_settings: bool,
    release_collapsed_island_key: bool,
    reactivate_pid: Option<i32>,
    deactivate_app: bool,
}

#[cfg(any(target_os = "macos", test))]
fn plan_macos_close(
    cleared_desktop: bool,
    settings_visible: bool,
    island_expanded: bool,
    previous_frontmost_pid: Option<i32>,
) -> OnboardingClosePlan {
    let hand_back_to_external = !settings_visible && !island_expanded;
    OnboardingClosePlan {
        unhide_apps: cleared_desktop,
        focus_settings: settings_visible,
        release_collapsed_island_key: hand_back_to_external,
        reactivate_pid: if hand_back_to_external { previous_frontmost_pid } else { None },
        deactivate_app: hand_back_to_external && previous_frontmost_pid.is_none(),
    }
}

#[cfg(target_os = "macos")]
fn finish_macos_close_on_main(app: &AppHandle, cleared_desktop: bool, mtm: objc2::MainThreadMarker) {
    let settings_visible = app
        .get_webview_window(crate::settings_window::WINDOW_LABEL)
        .is_some_and(|settings| settings.is_visible().unwrap_or(false));
    let island_expanded = crate::island::is_expanded();
    let previous = take_remembered_frontmost_app();
    let plan = plan_macos_close(cleared_desktop, settings_visible, island_expanded, previous);

    if plan.unhide_apps {
        crate::macos::desktop::unhide_all_applications();
    }
    if plan.release_collapsed_island_key {
        crate::macos::island_panel::release_collapsed_real_key(app, crate::island::WINDOW_LABEL);
    }
    let reactivated = plan.reactivate_pid.is_some_and(|pid| {
        crate::macos::island_panel::with_panel_key_suppressed(|| {
            crate::macos::apps::activate_main_window(pid)
        })
    });
    if !reactivated && (plan.deactivate_app || plan.reactivate_pid.is_some()) {
        crate::macos::island_panel::with_panel_key_suppressed(|| {
            objc2_app_kit::NSApplication::sharedApplication(mtm).deactivate();
        });
    }
    crate::island::passthrough::sync_after_overlay_close_on_main(app);
    if plan.focus_settings {
        keep_settings_in_front(app);
    }
}

#[cfg(target_os = "macos")]
fn finish_macos_close(app: &AppHandle, cleared_desktop: bool) {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        finish_macos_close_on_main(app, cleared_desktop, mtm);
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            finish_macos_close_on_main(&handle, cleared_desktop, mtm);
        }
    });
}

pub fn open(app: &AppHandle, clear: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    remember_external_frontmost_app();

    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        return reveal(&window);
    }

    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == WINDOW_LABEL)
        .ok_or_else(|| "Onboarding window config was not found.".to_string())?
        .clone();
    let cleared = clear && clear_desktop(app);
    if cleared {
        thread::sleep(DESKTOP_CLEAR_DELAY);
    }
    let window = WebviewWindowBuilder::from_config(app, &config)
        .map_err(|error| error.to_string())?
        .visible(false)
        .build()
        .map_err(|error| error.to_string())?;
    if let Some(screen) = crate::settings_window::island_screen(app) {
        let (position, size) = overlay_area(&screen);
        let _ = window.set_position(position);
        let _ = window.set_size(size);
    }
    let _ = window.set_ignore_cursor_events(true);
    #[cfg(target_os = "macos")]
    {
        let app = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                finish_macos_close(&app, cleared);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    if cleared {
        let app = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                restore_desktop(&app);
                keep_settings_in_front(&app);
            }
        });
    }
    overlay::start(app, window.clone());

    thread::spawn(move || {
        thread::sleep(SHOW_FALLBACK_DELAY);
        if !window.is_visible().unwrap_or(true) {
            let _ = reveal(&window);
        }
    });
    Ok(())
}

fn keep_settings_in_front(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(DESKTOP_CLEAR_DELAY);
        let settings = app
            .get_webview_window(crate::settings_window::WINDOW_LABEL)
            .filter(|settings| settings.is_visible().unwrap_or(false));
        if let Some(settings) = settings {
            let _ = settings.set_focus();
        }
    });
}

#[cfg(windows)]
fn clear_desktop(_app: &AppHandle) -> bool {
    crate::win32::desktop::minimize_all_windows()
}

#[cfg(windows)]
fn restore_desktop(_app: &AppHandle) {
    crate::win32::desktop::undo_minimize_all_windows();
}

#[cfg(target_os = "macos")]
fn clear_desktop(app: &AppHandle) -> bool {
    app.run_on_main_thread(crate::macos::desktop::hide_other_applications).is_ok()
}

#[cfg(target_os = "macos")]
fn overlay_area(screen: &Monitor) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    (*screen.position(), *screen.size())
}

#[cfg(not(target_os = "macos"))]
fn overlay_area(screen: &Monitor) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let area = screen.work_area();
    (area.position, area.size)
}

fn reveal(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    remember_external_frontmost_app();
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_onboarding_window(app: AppHandle, clear_desktop: Option<bool>) -> Result<(), String> {
    open(&app, clear_desktop.unwrap_or(false))
}

#[tauri::command]
pub async fn show_onboarding_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(WINDOW_LABEL)
        .ok_or_else(|| "Onboarding window was not found.".to_string())?;
    overlay::emit_safe_insets(&window);
    reveal(&window)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::onboarding_window::open_onboarding_window,
            crate::onboarding_window::show_onboarding_window,
            crate::onboarding_window::overlay::set_onboarding_card_rects,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::{plan_macos_close, OnboardingClosePlan};

    #[test]
    fn closing_onboarding_with_collapsed_island_hands_focus_back_even_when_desktop_was_not_cleared() {
        assert_eq!(
            plan_macos_close(false, false, false, Some(4242)),
            OnboardingClosePlan {
                unhide_apps: false,
                focus_settings: false,
                release_collapsed_island_key: true,
                reactivate_pid: Some(4242),
                deactivate_app: false,
            }
        );
        assert_eq!(
            plan_macos_close(true, false, false, None),
            OnboardingClosePlan {
                unhide_apps: true,
                focus_settings: false,
                release_collapsed_island_key: true,
                reactivate_pid: None,
                deactivate_app: true,
            }
        );
    }

    #[test]
    fn closing_onboarding_keeps_focus_inside_fuyu_when_settings_is_visible_or_island_is_expanded() {
        assert_eq!(
            plan_macos_close(false, true, false, Some(4242)),
            OnboardingClosePlan {
                unhide_apps: false,
                focus_settings: true,
                release_collapsed_island_key: false,
                reactivate_pid: None,
                deactivate_app: false,
            }
        );
        assert_eq!(
            plan_macos_close(true, false, true, Some(4242)),
            OnboardingClosePlan {
                unhide_apps: true,
                focus_settings: false,
                release_collapsed_island_key: false,
                reactivate_pid: None,
                deactivate_app: false,
            }
        );
    }
}
