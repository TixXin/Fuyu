use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::title::only_tab_titled;
use super::window_focus::{app_name, focus_window, FocusedWindow, WINDOWS_TERMINAL};
use crate::win32;

const MARKER_WAIT: Duration = Duration::from_millis(900);
const MARKER_POLL: Duration = Duration::from_millis(40);

pub(super) fn focus_host(chain: &[u32]) -> Option<FocusedWindow> {
    let window = win32::console_host::host_window(chain)?;
    let process_id = win32::process::window_process_id(window);
    let app = app_name(&win32::process::image_path(process_id)?);
    (app == WINDOWS_TERMINAL).then(|| focus_window(window, process_id, app, true))
}

pub(super) fn select_tab(focused: &FocusedWindow, title: Option<&str>, chain: &[u32]) -> bool {
    if focused.console_host {
        return select_marked_tab(focused, chain)
            || title.is_some_and(|title| win32::uia_tabs::select_tab(focused.window, |tabs| only_tab_titled(tabs, title)));
    }
    title.is_some_and(|title| select_titled_tab(focused, title))
}

fn marker() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.subsec_nanos());
    format!("Fuyu {nanos:08x}")
}

fn select_marked_tab(focused: &FocusedWindow, chain: &[u32]) -> bool {
    let marker = marker();
    let Some(previous) = win32::console_host::swap_title(chain, &marker) else {
        return false;
    };
    let deadline = Instant::now() + MARKER_WAIT;
    let selected = loop {
        if win32::uia_tabs::select_tab(focused.window, |tabs| tabs.iter().position(|tab| tab.contains(&marker))) {
            break true;
        }
        if Instant::now() >= deadline {
            break false;
        }
        thread::sleep(MARKER_POLL);
    };
    win32::console_host::restore_title(chain, &marker, &previous);
    selected
}

fn select_titled_tab(focused: &FocusedWindow, title: &str) -> bool {
    let choose = |tabs: &[String]| only_tab_titled(tabs, title);
    if win32::uia_tabs::select_tab(focused.window, choose) {
        return true;
    }
    let mut others = Vec::new();
    let _ = win32::window::for_each_top_level_window(|window| {
        if window != focused.window
            && win32::window::is_visible(window)
            && !win32::window::has_owner(window)
            && win32::process::window_process_id(window) == focused.process_id
        {
            others.push(window);
        }
    });
    let Some(window) = others.into_iter().find(|&window| win32::uia_tabs::select_tab(window, choose)) else {
        return false;
    };
    win32::window::allow_set_foreground_window(focused.process_id);
    if !win32::window::force_foreground(window) {
        win32::window::flash(window);
    }
    true
}
