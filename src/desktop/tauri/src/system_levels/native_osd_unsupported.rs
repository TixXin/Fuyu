use tauri::AppHandle;

pub(crate) fn init(_app: &AppHandle) {}

pub(crate) fn set_enabled(_enabled: bool) {}

pub(crate) fn notify_level_change() {}

pub(crate) fn shutdown() {}
