use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

use super::{fullscreen::program, order};
use crate::rules::front::{Front, FrontKind, is_flyout, is_renaming};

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
