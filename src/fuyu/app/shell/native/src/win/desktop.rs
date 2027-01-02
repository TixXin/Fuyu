use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, w},
};

use super::{fullscreen, order, screens::screens};
use crate::{
    desktop::{Desk, Seen, hides},
    rules::{fullscreen::windows::Report, topmost::SHELL_CLASSES},
};

const DEEPEST: usize = 1024;
const STILL: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0 | SWP_FRAMECHANGED.0);
const CARD: PCWSTR = w!("FuyuDesktopCard");
const HELPERS: [&str; 2] = ["WorkerW", "Progman"];

fn has_icons(window: HWND) -> bool {
    unsafe { FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), None) }.is_ok_and(|view| !view.is_invalid())
}

unsafe extern "system" fn with_icons(window: HWND, found: LPARAM) -> BOOL {
    let is_it = order::class(window) == "WorkerW" && has_icons(window);
    if is_it {
        unsafe { *(found.0 as *mut HWND) = window };
    }
    BOOL::from(!is_it)
}

pub(super) fn icons() -> Option<HWND> {
    let manager = unsafe { FindWindowW(w!("Progman"), None) }.ok().filter(|window| !window.is_invalid());
    if manager.is_some_and(has_icons) {
        return manager;
    }
    let mut worker = HWND::default();
    _ = unsafe { EnumWindows(Some(with_icons), LPARAM((&raw mut worker) as isize)) };
    Some(worker).filter(|worker| !worker.is_invalid()).or(manager)
}

fn is_card(window: HWND) -> bool {
    !unsafe { GetPropW(window, CARD) }.is_invalid()
}

pub(super) fn forget(window: HWND) {
    drop(unsafe { RemovePropW(window, CARD) });
}

fn is_between(window: HWND) -> bool {
    let shown = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    shown
        && !order::is_topmost(window)
        && !is_card(window)
        && order::frame(window).is_some_and(|area| !area.is_empty())
        && !HELPERS.contains(&order::class(window).as_str())
}

fn walk(from: HWND, way: GET_WINDOW_CMD) -> impl Iterator<Item = HWND> {
    let next = move |at: &HWND| unsafe { GetWindow(*at, way) }.ok().filter(|found| !found.is_invalid());
    std::iter::successors(Some(from), next).skip(1).take(DEEPEST)
}

fn sits_right(window: HWND, icons: HWND) -> bool {
    if order::is_topmost(window) {
        return false;
    }
    let below = walk(window, GW_HWNDNEXT).find(|below| *below == icons || is_between(*below));
    below == Some(icons)
}

fn right_after(window: HWND, icons: HWND) -> HWND {
    let above = walk(icons, GW_HWNDPREV).find(|above| *above != window && (order::is_topmost(*above) || is_between(*above)));
    above.filter(|above| !order::is_topmost(*above)).unwrap_or(HWND_TOP)
}

pub(super) fn hold(window: HWND, change: &mut WINDOWPOS) {
    change.flags |= SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    if !change.flags.contains(SWP_NOZORDER) && change.hwndInsertAfter == HWND_NOTOPMOST && order::is_topmost(window) {
        return;
    }
    let Some(icons) = icons() else {
        change.hwndInsertAfter = HWND_BOTTOM;
        change.flags &= !SWP_NOZORDER;
        return;
    };
    if change.flags.contains(SWP_NOZORDER) && sits_right(window, icons) {
        return;
    }
    change.hwndInsertAfter = right_after(window, icons);
    change.flags &= !SWP_NOZORDER;
}

pub(super) fn sit(window: HWND) {
    unsafe {
        let old = GetWindowLongPtrW(window, GWL_STYLE);
        let new = old & !(WS_MINIMIZEBOX.0 as isize);
        if old != new {
            SetWindowLongPtrW(window, GWL_STYLE, new);
        }
        drop(SetPropW(window, CARD, Some(HANDLE(window.0))));
        if order::is_topmost(window) {
            drop(SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STILL));
        }
        drop(SetWindowPos(window, Some(HWND_TOP), 0, 0, 0, 0, STILL));
    }
}

pub(super) fn settle(window: HWND) -> bool {
    let is_right = icons().is_none_or(|icons| sits_right(window, icons));
    if !is_right {
        sit(window);
    }
    !is_right
}

#[must_use]
pub fn desks() -> Vec<Desk> {
    let away = fullscreen::report() == Report::Away;
    let full = if away { Vec::new() } else { super::covered() };
    let all = fullscreen::all(&[]);
    let ordinary = |class: &str| !SHELL_CLASSES.contains(&class) && !HELPERS.contains(&class);
    let windows: Vec<_> = all.into_iter().filter(|look| !look.owned && !look.overlay && ordinary(&look.class)).collect();
    screens()
        .into_iter()
        .map(|screen| {
            let seen = if full.contains(&screen.area) {
                Seen::Fullscreen
            } else if away || windows.iter().any(|look| hides(&look.area, &screen.work)) {
                Seen::Covered
            } else {
                Seen::Open
            };
            Desk { screen, seen }
        })
        .collect()
}

#[cfg(test)]
mod tests;
