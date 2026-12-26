use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

use super::{browsers::is_browser, fullscreen::program, order};
use crate::rules::{
    browsers::file_name,
    front::{Front, FrontApp, FrontKind, is_flyout, is_renaming},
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
