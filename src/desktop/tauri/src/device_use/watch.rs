use fuyu_kernel::device_use::watch::{self, Watcher, CHANGED_EVENT};

use super::source;

fn watcher() -> &'static Watcher {
    watch::global(|| Watcher::new(source(), |changed| fuyu_kernel::settings::send_everywhere(CHANGED_EVENT, changed)))
}

#[tauri::command]
pub fn watch_device_use(window: tauri::Window) {
    watcher().subscribe(window.label());
}

#[tauri::command]
pub fn unwatch_device_use(window: tauri::Window) {
    watcher().unsubscribe(window.label());
}

pub(crate) fn shutdown() {
    watch::shutdown_global();
}
