use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::BOOL,
};

use crate::{
    rules::{
        focus::may_get_it_back,
        topmost::{Above, Cover, SHELL_CLASSES, covers, is_lost},
    },
    screen::Pixels,
};

const LOOK_ABOVE: usize = 64;
const AGAIN: usize = 3;
const PATIENCE_MS: u32 = 200;
const STILL: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0);

pub(super) fn style(window: HWND) -> WINDOW_EX_STYLE {
    WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32)
}

pub(super) fn restyle(window: HWND, add: WINDOW_EX_STYLE, take: WINDOW_EX_STYLE) {
    let (old, new) = (style(window).0, style(window).0 & !take.0 | add.0);
    if old != new {
        unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, new as isize) };
    }
}

pub(super) fn without_frame(window: HWND) {
    let old = WINDOW_STYLE(unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32);
    let new = WINDOW_STYLE(old.0 & !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0)) | WS_POPUP;
    unsafe { SetWindowLongPtrW(window, GWL_STYLE, new.0 as isize) };
}

pub(super) fn frame(window: HWND) -> Option<Pixels> {
    let mut area = RECT::default();
    unsafe { GetWindowRect(window, &mut area) }.ok().map(|()| area.into())
}

pub(super) fn is_topmost(window: HWND) -> bool {
    style(window).contains(WS_EX_TOPMOST)
}

pub(super) fn set_topmost(window: HWND, on: bool, send_back: bool) -> bool {
    let put = |after: HWND| unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, STILL) }.is_ok();
    if on {
        put(HWND_TOPMOST) && (is_topmost(window) || (0..AGAIN).any(|_| put(HWND_NOTOPMOST) && put(HWND_TOPMOST) && is_topmost(window)))
    } else if send_back {
        put(HWND_NOTOPMOST) && put(HWND_BOTTOM)
    } else {
        put(HWND_NOTOPMOST)
    }
}

pub(super) fn never_topmost(window: HWND) {
    drop(unsafe { SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, STILL) });
}

fn above(window: HWND) -> Vec<HWND> {
    std::iter::successors(Some(window), |at| unsafe { GetWindow(*at, GW_HWNDPREV) }.ok().filter(|found| !found.is_invalid())).skip(1).take(LOOK_ABOVE).collect()
}

pub(super) fn owner_process(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

pub(super) fn class(window: HWND) -> String {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

pub(super) fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32) }.is_ok() && cloaked != 0
}

pub(super) fn screen_of(window: HWND) -> Option<(Pixels, Pixels)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool().then(|| (info.rcMonitor.into(), info.rcWork.into()))
}

pub(super) enum Place {
    Lost,
    Kept(Option<Cover>),
}

pub(super) fn look(window: HWND, over_top_bar: bool) -> Place {
    let above = above(window);
    if is_lost(is_topmost(window), above.iter().map(|other| is_topmost(*other))) {
        return Place::Lost;
    }
    let Some(own) = frame(window) else { return Place::Kept(None) };
    let screen = over_top_bar.then(|| screen_of(window)).flatten();
    let covering = |other: &HWND| {
        let other_window = about(*other)?;
        covers(&other_window, &own, screen).then_some(Cover { window: other.0 as isize, class: other_window.class })
    };
    Place::Kept(above.iter().find_map(covering))
}

fn about(window: HWND) -> Option<Above> {
    let style = style(window);
    Some(Above {
        area: frame(window)?,
        seen: unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() } && !is_cloaked(window),
        own: owner_process(window) == unsafe { GetCurrentProcessId() },
        lets_clicks_through: style.contains(WS_EX_TRANSPARENT),
        popup: (style & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)).0 != 0,
        class: class(window),
    })
}

pub(super) fn is_front(window: HWND) -> bool {
    unsafe { GetForegroundWindow() == window }
}

pub(super) fn front() -> Option<HWND> {
    Some(unsafe { GetForegroundWindow() }).filter(|front| !front.is_invalid())
}

pub(super) fn bring_forward(window: HWND) -> bool {
    if is_front(window) {
        return true;
    }
    let joined = front().and_then(Joined::to);
    _ = unsafe { SetForegroundWindow(window) };
    drop(joined);
    is_front(window)
}

struct Joined {
    own: u32,
    other: u32,
}

impl Joined {
    fn to(front: HWND) -> Option<Self> {
        let (own, other) = unsafe { (GetCurrentThreadId(), GetWindowThreadProcessId(front, None)) };
        let joins = other != 0 && other != own && answers(front) && unsafe { AttachThreadInput(own, other, true) }.as_bool();
        joins.then_some(Self { own, other })
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        _ = unsafe { AttachThreadInput(self.own, self.other, false) };
    }
}

fn answers(window: HWND) -> bool {
    let how = SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT;
    unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), how, PATIENCE_MS, None) }.0 != 0
}

pub(super) fn give_front_to(window: HWND) {
    unsafe {
        if !may_get_it_back(IsWindow(Some(window)).as_bool(), IsWindowVisible(window).as_bool(), IsIconic(window).as_bool()) {
            return;
        }
        if !SetForegroundWindow(window).as_bool() {
            let calm = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: window, dwFlags: FLASHW_STOP, ..Default::default() };
            _ = FlashWindowEx(&calm);
        }
    }
}

fn can_take_front(window: HWND, excluded_process: u32) -> bool {
    let valid = unsafe { IsWindow(Some(window)).as_bool() && IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    if !valid || is_cloaked(window) || owner_process(window) == excluded_process {
        return false;
    }
    let plain = WINDOW_STYLE(unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32);
    if plain.contains(WS_DISABLED) {
        return false;
    }
    let extra = style(window);
    if (extra & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT)).0 != 0 {
        return false;
    }
    !SHELL_CLASSES.contains(&class(window).as_str()) && frame(window).is_some_and(|area| !area.is_empty())
}

fn front_candidates(window: HWND, excluded_process: u32) -> impl Iterator<Item = HWND> {
    std::iter::successors(Some(window), |at| unsafe { GetWindow(*at, GW_HWNDNEXT) }.ok().filter(|found| !found.is_invalid()))
        .skip(1)
        .take(1024)
        .filter(move |candidate| can_take_front(*candidate, excluded_process))
}

#[cfg(test)]
pub(super) fn next_front_candidate(window: HWND, excluded_process: u32) -> Option<HWND> {
    front_candidates(window, excluded_process).next()
}

pub(super) fn yield_front(window: HWND) {
    if !is_front(window) {
        return;
    }
    let own = unsafe { GetCurrentProcessId() };
    for other in front_candidates(window, own).take(8) {
        give_front_to(other);
        if !is_front(window) {
            return;
        }
    }
    let shell = unsafe { GetShellWindow() };
    if !shell.is_invalid() && shell != window {
        _ = unsafe { SetForegroundWindow(shell) };
    }
    if is_front(window) {
        drop(unsafe { SetFocus(None) });
    }
}

pub(super) fn cloak(window: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let on = BOOL::from(on);
    drop(unsafe { DwmSetWindowAttribute(window, DWMWA_CLOAK, (&raw const on).cast(), size_of::<BOOL>() as u32) });
}

#[cfg(test)]
mod tests;
