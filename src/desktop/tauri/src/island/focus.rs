use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

use super::focus_slots::{hands_foreground_back, FocusSlots};
use super::main_window;
use crate::win32;

static FOCUS_SLOTS: FocusSlots = FocusSlots::new();

fn hwnd_target(window: HWND) -> isize {
    if window.is_invalid() {
        0
    } else {
        window.0 as isize
    }
}

fn hand_foreground_back(island: HWND, previous: HWND) {
    let island_in_front = win32::window::foreground_window() == island;
    if !hands_foreground_back(island_in_front, win32::window::is_visible(previous), win32::window::is_minimized(previous)) {
        return;
    }
    if !win32::window::bring_to_foreground(previous) {
        win32::window::stop_flashing(previous);
    }
}

fn restore_foreground(island: HWND, target: isize) {
    hand_foreground_back(island, HWND(target as *mut _));
}

fn take_focus(app: &AppHandle, lift_no_activate: bool, note: impl FnOnce(isize)) -> Result<bool, String> {
    if win32::input::is_left_button_down() {
        return Ok(false);
    }
    let window = main_window(app)?;
    if lift_no_activate {
        set_click_activation(&window, true);
    }
    let island = window.hwnd().map_err(|error| error.to_string())?;
    let foreground = win32::window::foreground_window();
    if foreground == island {
        note(0);
        return Ok(true);
    }
    if !win32::window::activate_from_background(island) {
        return Ok(true);
    }
    note(hwnd_target(foreground));
    window.set_focus().map_err(|error| error.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn take_island_hover_focus(app: AppHandle) -> Result<bool, String> {
    take_focus(&app, false, |target| FOCUS_SLOTS.note_hover(target))
}

#[tauri::command]
pub fn take_island_click_focus(app: AppHandle) -> Result<bool, String> {
    take_focus(&app, true, |target| FOCUS_SLOTS.note_expanded(target))
}

pub(crate) fn focus_island_for_shortcut(window: &WebviewWindow) {
    set_click_activation(window, true);
    let Ok(island) = window.hwnd() else {
        return;
    };
    let foreground = win32::window::foreground_window();
    if foreground == island {
        FOCUS_SLOTS.note_expanded(0);
        let _ = window.set_focus();
        return;
    }
    let activated = win32::window::activate_from_background(island);
    let _ = window.set_focus();
    if activated || win32::window::foreground_window() == island {
        FOCUS_SLOTS.note_expanded(hwnd_target(foreground));
    }
}

pub(crate) fn show_island_at_startup(window: &WebviewWindow) -> Result<(), String> {
    let island = window.hwnd().map_err(|error| error.to_string())?;
    let previous = win32::window::foreground_window();
    window.show().map_err(|error| error.to_string())?;
    if previous != island && !previous.is_invalid() {
        hand_foreground_back(island, previous);
    }
    crate::tray::refresh_now(window.app_handle());
    Ok(())
}

pub(crate) fn show_island(window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    crate::tray::refresh_now(window.app_handle());
    Ok(())
}

pub(crate) fn set_click_activation(window: &WebviewWindow, activates: bool) {
    if let Ok(island) = window.hwnd() {
        win32::window::set_no_activate(island, !activates);
    }
}

pub(crate) fn hand_focus_to_game(_window: &WebviewWindow) {
    let own = std::process::id();
    let foreground = win32::window::foreground_window();
    if foreground.is_invalid() || win32::window::process_id(foreground) != own {
        return;
    }
    let remembered = FOCUS_SLOTS
        .take_expanded()
        .or_else(|| FOCUS_SLOTS.take_hover())
        .map(|target| HWND(target as *mut _))
        .filter(|target| win32::window::is_visible(*target) && win32::window::process_id(*target) != own);
    if let Some(target) = remembered.or_else(|| win32::window::topmost_fullscreen_window(own)) {
        win32::window::force_foreground(target);
    }
}

pub(crate) fn island_mode_synced(window: &WebviewWindow, expanded: bool) {
    super::watch::note_interaction_ready();
    set_click_activation(window, expanded);
    if expanded {
        return;
    }
    let Some(previous) = FOCUS_SLOTS.take_expanded() else {
        return;
    };
    if let Ok(island) = window.hwnd() {
        restore_foreground(island, previous);
    }
}

#[tauri::command]
pub fn release_island_hover_focus(app: AppHandle) -> Result<bool, String> {
    if win32::input::is_left_button_down() {
        return Ok(false);
    }
    let Some(previous) = FOCUS_SLOTS.take_hover() else {
        return Ok(true);
    };
    let island = main_window(&app)?.hwnd().map_err(|error| error.to_string())?;
    restore_foreground(island, previous);
    Ok(true)
}

#[tauri::command]
pub fn island_is_foreground(app: AppHandle) -> Result<bool, String> {
    let island = main_window(&app)?.hwnd().map_err(|error| error.to_string())?;
    Ok(win32::window::foreground_window() == island
        || crate::screenshot::keeps_island_open()
        || crate::file_shelf::keeps_island_open())
}
