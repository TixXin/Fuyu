use std::{
    path::Path,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
    thread,
    time::Duration,
};
use tauri::{AppHandle, WebviewWindow};
use windows::Win32::Foundation::HWND;

use crate::win32;

const SHELL_FLYOUT_PROCESSES: &[&str] = &["startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe"];
const WATCH_POLL: Duration = Duration::from_millis(120);

static ALLOW_ACTIVATE: AtomicBool = AtomicBool::new(true);
static PASSIVE_WINDOW: AtomicIsize = AtomicIsize::new(0);

fn is_shell_flyout_process(path: &str) -> bool {
    let name = Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or_default().to_ascii_lowercase();
    SHELL_FLYOUT_PROCESSES.contains(&name.as_str())
}

fn handle(value: isize) -> HWND {
    HWND(value as *mut core::ffi::c_void)
}

pub(super) fn is_shell_flyout(window: isize) -> bool {
    window != 0
        && win32::process::image_path(win32::process::window_process_id(handle(window))).is_some_and(|path| is_shell_flyout_process(&path))
}

pub(super) fn active() -> bool {
    PASSIVE_WINDOW.load(Ordering::SeqCst) != 0
}

pub(super) fn show(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    ALLOW_ACTIVATE.store(false, Ordering::SeqCst);
    win32::window::set_no_activate(hwnd, true);
    win32::window::install_no_activate_guard(hwnd, &ALLOW_ACTIVATE);
    win32::window::show_without_activating(hwnd);
    PASSIVE_WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
    watch(app.clone(), hwnd.0 as isize);
    Ok(())
}

pub(super) fn end() {
    let window = PASSIVE_WINDOW.swap(0, Ordering::SeqCst);
    ALLOW_ACTIVATE.store(true, Ordering::SeqCst);
    if window != 0 {
        win32::window::set_no_activate(handle(window), false);
    }
}

pub(super) fn take_focus(window: &WebviewWindow) {
    end();
    let _ = window.set_focus();
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::window::activate_from_background(hwnd);
    }
}

fn watch(app: AppHandle, window: isize) {
    thread::spawn(move || loop {
        thread::sleep(WATCH_POLL);
        if PASSIVE_WINDOW.load(Ordering::SeqCst) != window {
            return;
        }
        if !win32::window::is_visible(handle(window)) {
            end();
            return;
        }
        let foreground = win32::window::foreground_window().0 as isize;
        if foreground == window || is_shell_flyout(foreground) {
            continue;
        }
        let main = app.clone();
        let _ = app.run_on_main_thread(move || {
            if PASSIVE_WINDOW.load(Ordering::SeqCst) == window {
                let _ = super::hide_on_blur(&main);
                end();
            }
        });
        return;
    });
}

#[cfg(test)]
mod tests {
    use super::is_shell_flyout_process;

    #[test]
    fn start_menu_and_its_search_count_as_shell_flyouts() {
        assert!(is_shell_flyout_process(r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"));
        assert!(is_shell_flyout_process(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"));
        assert!(is_shell_flyout_process(r"C:\Windows\SystemApps\Microsoft.Windows.Search_cw5n1h2txyewy\SearchApp.exe"));
        assert!(!is_shell_flyout_process(r"C:\Windows\explorer.exe"));
        assert!(!is_shell_flyout_process(r"C:\Program Files\Notepad++\notepad++.exe"));
        assert!(!is_shell_flyout_process(""));
    }
}
