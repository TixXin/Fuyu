mod beside;
mod seed;

pub(crate) use fuyu_kernel::dev_lane::{
    identifier, lane, port, refuse_in_preview, service, watches_installed_island, BESIDE_LOOK_EVERY,
};
pub(crate) use seed::before_start;

#[cfg(target_os = "macos")]
pub(crate) fn separate_webview_storage(lane: u32) {
    crate::macos::process_name::set_process_name(&format!("fuyu-lane-{lane}"));
}

pub(crate) fn stage_x(monitor: (i32, i32, i32), window: (i32, i32), scale: f64) -> i32 {
    fuyu_kernel::dev_lane::stage_x_with(monitor, window, scale, beside::decide)
}

pub(crate) fn poll_installed_island(window: &tauri::WebviewWindow) {
    if watches_installed_island() {
        beside::poll(window);
    }
}
