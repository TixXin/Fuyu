use tauri::{AppHandle, Manager, WebviewWindow};

use super::main_window;

#[tauri::command]
pub fn take_island_hover_focus() -> Result<bool, String> {
    Ok(false)
}

#[tauri::command]
pub fn release_island_hover_focus() -> Result<bool, String> {
    Ok(true)
}

#[tauri::command]
pub fn island_is_foreground(app: AppHandle) -> Result<bool, String> {
    Ok(main_window(&app)?.is_focused().map_err(|error| error.to_string())?
        || crate::screenshot::keeps_island_open()
        || crate::file_shelf::keeps_island_open())
}

#[tauri::command]
pub fn take_island_click_focus() -> Result<bool, String> {
    Ok(true)
}

pub(crate) fn set_click_activation(_window: &WebviewWindow, _activates: bool) {}

pub(crate) fn island_mode_synced(_window: &WebviewWindow, _expanded: bool) {
    super::watch::note_interaction_ready();
}

pub(crate) fn hand_focus_to_game(_window: &WebviewWindow) {}

pub(crate) fn show_island_at_startup(window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    crate::tray::refresh_now(window.app_handle());
    Ok(())
}

pub(crate) fn show_island(window: &WebviewWindow) -> Result<(), String> {
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())?;
    crate::tray::refresh_now(window.app_handle());
    Ok(())
}

pub(crate) fn focus_island_for_shortcut(window: &WebviewWindow) {
    let _ = window.set_focus();
}
