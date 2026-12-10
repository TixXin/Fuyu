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
const FLYOUT_GAP: i32 = 12;

type Rect = (i32, i32, i32, i32);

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

fn beside(flyout: Rect, (x, y): (i32, i32), (width, height): (i32, i32), area: Rect) -> (i32, i32) {
    let overlaps = x < flyout.2 && x + width > flyout.0 && y < flyout.3 && y + height > flyout.1;
    if !overlaps {
        return (x, y);
    }
    let fit_y = y.clamp(area.1, (area.3 - height).max(area.1));
    let fit_x = x.clamp(area.0, (area.2 - width).max(area.0));
    if flyout.2 + FLYOUT_GAP + width <= area.2 {
        (flyout.2 + FLYOUT_GAP, fit_y)
    } else if flyout.0 - FLYOUT_GAP - width >= area.0 {
        (flyout.0 - FLYOUT_GAP - width, fit_y)
    } else if flyout.1 - FLYOUT_GAP - height >= area.1 {
        (fit_x, flyout.1 - FLYOUT_GAP - height)
    } else {
        (x, y)
    }
}

pub(super) fn clear_of_flyout(app: &AppHandle, flyout: isize, position: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let Some(rect) = win32::window::window_rect(handle(flyout)) else {
        return position;
    };
    let center = (f64::from(rect.left + rect.right) / 2.0, f64::from(rect.top + rect.bottom) / 2.0);
    let Some(monitor) = app.monitor_from_point(center.0, center.1).ok().flatten() else {
        return position;
    };
    let work = monitor.work_area();
    let area = (
        work.position.x,
        work.position.y,
        work.position.x + work.size.width as i32,
        work.position.y + work.size.height as i32,
    );
    beside((rect.left, rect.top, rect.right, rect.bottom), position, size, area)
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
    use super::{beside, is_shell_flyout_process};

    const AREA: (i32, i32, i32, i32) = (0, 0, 1920, 1032);

    #[test]
    fn a_popup_clear_of_the_start_menu_stays_where_it_is() {
        assert_eq!(beside((0, 160, 880, 1032), (1000, 200), (380, 559), AREA), (1000, 200));
    }

    #[test]
    fn a_popup_under_the_start_menu_moves_beside_it() {
        assert_eq!(beside((0, 160, 880, 1032), (308, 208), (380, 559), AREA), (892, 208));
        assert_eq!(beside((1040, 160, 1920, 1032), (1200, 600), (380, 559), AREA), (648, 473));
        assert_eq!(beside((420, 300, 1500, 1032), (600, 500), (380, 200), (0, 0, 1800, 1032)), (28, 500));
    }

    #[test]
    fn a_popup_with_no_room_beside_the_start_menu_goes_above_it_or_stays() {
        assert_eq!(beside((100, 600, 1820, 1032), (700, 700), (380, 300), AREA), (700, 288));
        assert_eq!(beside((0, 0, 1920, 1032), (700, 300), (380, 559), AREA), (700, 300));
    }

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
