use windows::{Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::*}, core::BOOL};

use super::{browsers::is_browser, fullscreen::program, order};
use crate::rules::{
    browsers::file_name,
    front::{Front, FrontApp, FrontKind, OpenApp, is_flyout, is_renaming, listed},
    topmost::SHELL_CLASSES,
};

const DEEPEST: usize = 24;

fn focused(window: HWND) -> Option<HWND> {
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let mut about = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(thread, &mut about) }.ok()?;
    Some(about.hwndFocus).filter(|focus| thread != 0 && !focus.is_invalid())
}

fn classes(window: HWND) -> Vec<String> {
    let up = |at: &HWND| Some(unsafe { GetAncestor(*at, GA_PARENT) }).filter(|parent| *at != window && !parent.is_invalid() && parent != at);
    std::iter::successors(focused(window), up).take(DEEPEST).map(order::class).collect()
}

pub(super) fn app(island: HWND, before: Option<FrontApp>) -> Option<FrontApp> {
    let window = order::front()?;
    let process = order::owner_process(window);
    if process == std::process::id() {
        return before;
    }
    if SHELL_CLASSES.contains(&order::class(window).as_str()) {
        return None;
    }
    let path = program(process)?;
    let screen = |window| order::screen_of(window).map(|(screen, _)| screen);
    Some(FrontApp {
        process: file_name(&path).to_owned(),
        here: screen(window) == screen(island),
        maximized: unsafe { IsZoomed(window).as_bool() && !IsIconic(window).as_bool() },
        browser: is_browser(&path),
    })
}

#[must_use]
pub fn front() -> Option<Front> {
    let window = order::front()?;
    let kind = if program(order::owner_process(window)).is_some_and(|program| is_flyout(&program)) {
        FrontKind::Flyout(order::frame(window)?)
    } else if is_renaming(&classes(window)) {
        FrontKind::Renaming
    } else {
        FrontKind::Plain
    };
    Some(Front { id: window.0 as isize, kind })
}

const NOT_APPS: [&str; 3] = ["explorer.exe", "applicationframehost.exe", "textinputhost.exe"];

unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
    unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
    BOOL::from(true)
}

fn is_app(window: HWND) -> bool {
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    let shown = unsafe { IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 };
    shown
        && !owned
        && !order::style(window).contains(WS_EX_TOOLWINDOW)
        && !order::is_cloaked(window)
}

#[must_use]
pub fn open_apps() -> Vec<OpenApp> {
    let mut windows: Vec<HWND> = Vec::new();
    _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut windows) as isize)) };
    listed(windows.into_iter().filter(|window| is_app(*window)).filter_map(|window| {
        let process = order::owner_process(window);
        if process == std::process::id() {
            return None;
        }
        let path = program(process)?;
        let file = file_name(&path).to_owned();
        if file.is_empty() || NOT_APPS.iter().any(|one| one.eq_ignore_ascii_case(&file)) {
            return None;
        }
        let name = file.rsplit_once('.').map_or(file.as_str(), |(name, _)| name).to_owned();
        Some(OpenApp { process: file, name })
    }).collect())
}
