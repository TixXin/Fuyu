use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::Threading::{AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId},
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

use crate::{
    rules::topmost::{Cover, SHELL_CLASSES, is_top_bar},
    screen::Pixels,
};

const LOOK_ABOVE: usize = 64;
const AGAIN: usize = 3;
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

pub(super) fn frame(window: HWND) -> Option<Pixels> {
    let mut area = RECT::default();
    unsafe { GetWindowRect(window, &mut area) }.ok().map(|()| area.into())
}

pub(super) fn is_topmost(window: HWND) -> bool {
    style(window).contains(WS_EX_TOPMOST)
}

pub(super) fn set_topmost(window: HWND, on: bool) -> bool {
    let put = |after: HWND| unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, STILL) }.is_ok();
    if on {
        put(HWND_TOPMOST) && (is_topmost(window) || (0..AGAIN).any(|_| put(HWND_NOTOPMOST) && put(HWND_TOPMOST) && is_topmost(window)))
    } else {
        put(HWND_NOTOPMOST) && put(HWND_BOTTOM)
    }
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
    if !is_topmost(window) || above.iter().any(|other| !is_topmost(*other)) {
        return Place::Lost;
    }
    let Some(own) = frame(window) else { return Place::Kept(None) };
    let screen = over_top_bar.then(|| screen_of(window)).flatten();
    let process = unsafe { GetCurrentProcessId() };
    let covers = |other: &HWND| {
        let area = frame(*other)?;
        let shown = unsafe { IsWindowVisible(*other).as_bool() && !IsIconic(*other).as_bool() };
        if !shown || area.overlap(&own).is_none() || owner_process(*other) == process || is_cloaked(*other) {
            return None;
        }
        let style = style(*other);
        if style.contains(WS_EX_TRANSPARENT) {
            return None;
        }
        if (style & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)).0 != 0 && !screen.is_some_and(|(screen, work)| is_top_bar(&area, &screen, &work)) {
            return None;
        }
        let class = class(*other);
        (!SHELL_CLASSES.contains(&class.as_str())).then_some(Cover { window: other.0 as isize, class })
    };
    Place::Kept(above.iter().find_map(covers))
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
    unsafe {
        let own = GetCurrentThreadId();
        let other = front().map_or(0, |front| GetWindowThreadProcessId(front, None));
        let joined = other != 0 && other != own && AttachThreadInput(own, other, true).as_bool();
        _ = SetForegroundWindow(window);
        if joined {
            _ = AttachThreadInput(own, other, false);
        }
    }
    is_front(window)
}

pub(super) fn give_front_to(window: HWND) {
    unsafe {
        if !IsWindow(Some(window)).as_bool() || !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return;
        }
        if !SetForegroundWindow(window).as_bool() {
            let calm = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: window, dwFlags: FLASHW_STOP, ..Default::default() };
            _ = FlashWindowEx(&calm);
        }
    }
}

pub(super) fn cloak(window: HWND, on: bool) {
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
    let on = BOOL::from(on);
    drop(unsafe { DwmSetWindowAttribute(window, DWMWA_CLOAK, (&raw const on).cast(), size_of::<BOOL>() as u32) });
}
