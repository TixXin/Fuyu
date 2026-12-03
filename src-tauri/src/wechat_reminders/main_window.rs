use std::{path::Path, thread, time::Duration};
use windows::Win32::Foundation::HWND;

use crate::user_error::UserError;
use crate::win32;

pub(super) struct WeChatWindow {
    pub(super) handle: HWND,
    pub(super) started_at: u64,
    pub(super) main_sized: bool,
    pub(super) visible: bool,
}

pub(super) struct WindowSearch {
    executable: String,
    pub(super) found: Vec<WeChatWindow>,
    running: bool,
}

pub(super) fn preferred_window(windows: &[WeChatWindow]) -> Option<&WeChatWindow> {
    windows
        .iter()
        .filter(|window| window.main_sized)
        .min_by_key(|window| (!window.visible, window.started_at))
}

fn find_wechat_window(search: &mut WindowSearch, window: HWND) {
    let process_id = win32::process::window_process_id(window);
    let Some(path) = win32::process::image_path(process_id) else {
        return;
    };
    if !path.eq_ignore_ascii_case(&search.executable) {
        return;
    }
    let started_at = win32::process_times::start_time(process_id).unwrap_or(u64::MAX);
    search.running = true;
    let title = win32::window::window_text(window, 32);
    if !["微信", "WeChat", "Weixin"].contains(&title.as_str()) {
        return;
    }
    let main_sized = win32::window::normal_position(window).is_some_and(|position| {
        position.right - position.left >= 500 && position.bottom - position.top >= 300
    });
    search.found.push(WeChatWindow {
        handle: window,
        started_at,
        main_sized,
        visible: win32::window::is_visible(window),
    });
}

pub(super) fn main_window(executable: &Path) -> Option<HWND> {
    let search = existing_wechat_windows(executable).ok()?;
    preferred_window(&search.found).map(|window| window.handle)
}

pub(super) fn existing_wechat_windows(executable: &std::path::Path) -> Result<WindowSearch, UserError> {
    let mut search = WindowSearch {
        executable: executable.to_string_lossy().into_owned(),
        found: Vec::new(),
        running: false,
    };
    win32::window::for_each_top_level_window(|window| find_wechat_window(&mut search, window))
        .map_err(|error| UserError::new("wechat.findWindow", "Could not look up running WeChat windows.").detail(error))?;
    Ok(search)
}

pub(super) fn activate_existing_wechat(executable: &std::path::Path) -> Result<bool, UserError> {
    let search = existing_wechat_windows(executable)?;
    if !search.running {
        return Ok(false);
    }
    let original = preferred_window(&search.found).ok_or_else(|| {
        UserError::new(
            "wechat.noMainWindow",
            "WeChat is running, but no main window was found; open and sign in to WeChat from the system tray first.",
        )
    })?;
    let expected_process = win32::process::window_process_id(original.handle);
    tauri_plugin_opener::open_url("weixin://", None::<&str>).map_err(|error| {
        UserError::new(
            "wechat.openProtocol",
            "Could not bring WeChat back via its registered protocol; open WeChat from the system tray.",
        )
        .detail(error)
    })?;
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(50));
        let current = existing_wechat_windows(executable)?;
        if let Some(window) = preferred_window(&current.found) {
            let process_id = win32::process::window_process_id(window.handle);
            if process_id == expected_process
                && window.visible
                && !win32::window::is_minimized(window.handle)
            {
                return Ok(true);
            }
        }
    }
    Err(UserError::new(
        "wechat.restoreFailed",
        "WeChat did not restore its main window; double-click the WeChat icon in the system tray.",
    ))
}
