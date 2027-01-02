use std::mem::size_of;

use app_system_base::{
    Error, OsResultExt, Result,
    subscription::Subscription,
    window::{Messages, Window as Listener},
};
use fuyu_system_desktop::windows::{Bounds, Window, WindowState};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::WindowsAndMessaging::{
            BringWindowToTop, DeregisterShellHookWindow, EnumWindows, GW_OWNER, GWL_EXSTYLE,
            GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowPlacement,
            GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, HSHELL_HIGHBIT, HSHELL_REDRAW,
            IsIconic, IsWindow, IsWindowVisible, IsZoomed, RegisterShellHookWindow,
            RegisterWindowMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow, WINDOWPLACEMENT,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, w},
};

mod place;
mod state;

use super::{Desk, flash::Told};
use place::place;
use state::set_state;
use crate::apps::{cloaked, process_of, program_of};

const DESKTOP_CLASSES: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];
const SHELL_PARTS: [&str; 3] = [
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
];
const FLASH: u32 = HSHELL_REDRAW | HSHELL_HIGHBIT;
const TITLE_UNITS: usize = 512;
const SMALLEST_SIDE: i32 = 8;

#[derive(Default)]
pub struct System;

impl Desk for System {
    fn list(&self) -> Result<Vec<Window>> {
        unsafe extern "system" fn keep(window: HWND, found: LPARAM) -> BOOL {
            unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(window);
            true.into()
        }
        let mut found: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(keep), LPARAM(&raw mut found as isize)) }.os()?;
        Ok(found.into_iter().filter_map(listed).collect())
    }

    fn front(&self) -> Option<Window> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return None;
        }
        let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
        if is_front_skipped(&class(window), ex_style, cloaked(window)) {
            return None;
        }
        Some(describe(window, title(window)))
    }

    fn focus(&self, id: u64) -> Result<()> {
        let window = HWND(id as usize as *mut _);
        if id == 0 || !unsafe { IsWindow(Some(window)) }.as_bool() {
            return Err(Error::gone("there is no such window"));
        }
        if bring_forward(window) {
            Ok(())
        } else {
            Err(Error::failed("Windows did not let the window come forward"))
        }
    }

    fn owner(&self, id: u64) -> Option<u32> {
        let window = HWND(id as usize as *mut _);
        let there = id != 0 && unsafe { IsWindow(Some(window)) }.as_bool();
        there.then(|| process_of(window))
    }

    fn place(&self, id: u64, bounds: Bounds) -> Result<Bounds> {
        place(HWND(id as usize as *mut _), bounds)
    }

    fn set_state(&self, id: u64, state: WindowState) -> Result<()> {
        set_state(HWND(id as usize as *mut _), state)
    }

    fn watch_flashes(&self, told: Told) -> Result<Subscription> {
        let listener = Messages::default().open()?;
        let heard = hear_flashes(&listener, told)?;
        listener.run(|window| unsafe { RegisterShellHookWindow(window) }.ok().os())??;
        Ok(Subscription::new(move || {
            let _ = listener.run(|window| unsafe { DeregisterShellHookWindow(window) }.ok());
            drop(heard);
        }))
    }
}

fn hear_flashes(listener: &Listener, told: Told) -> Result<Subscription> {
    let hook = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    if hook == 0 {
        return Err(Error::failed("Windows does not tell about the taskbar"));
    }
    Ok(listener.listen(hook, move |message| {
        if message.wparam.0 as u32 == FLASH {
            let window = HWND(message.lparam.0 as *mut _);
            if unsafe { IsWindow(Some(window)) }.as_bool() {
                told(describe(window, title(window)));
            }
        }
        None
    }))
}

fn bring_forward(window: HWND) -> bool {
    let is_front = || unsafe { GetForegroundWindow() } == window;
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if is_front() || (SetForegroundWindow(window).as_bool() && is_front()) {
            return true;
        }
        let front = GetForegroundWindow();
        let other = if front.is_invalid() {
            0
        } else {
            GetWindowThreadProcessId(front, None)
        };
        let own = GetCurrentThreadId();
        let joined = other != 0 && other != own && AttachThreadInput(own, other, true).as_bool();
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        if joined {
            let _ = AttachThreadInput(own, other, false);
        }
    }
    is_front()
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 256];
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

fn title(window: HWND) -> String {
    let mut text = [0u16; TITLE_UNITS];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
}

fn is_front_skipped(class_name: &str, ex_style: u32, is_cloaked: bool) -> bool {
    is_cloaked
        || ex_style & WS_EX_TOOLWINDOW.0 != 0
        || DESKTOP_CLASSES.contains(&class_name)
        || SHELL_PARTS.contains(&class_name)
}

fn listed(window: HWND) -> Option<Window> {
    let passed_over = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
    unsafe {
        if !IsWindowVisible(window).as_bool()
            || GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid())
            || GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & passed_over != 0
            || cloaked(window)
        {
            return None;
        }
    }
    let class = class(window);
    if DESKTOP_CLASSES.contains(&class.as_str()) || SHELL_PARTS.contains(&class.as_str()) {
        return None;
    }
    let title = title(window);
    if title.trim().is_empty() {
        return None;
    }
    let found = describe(window, title);
    (found.bounds.width >= SMALLEST_SIDE && found.bounds.height >= SMALLEST_SIDE).then_some(found)
}

fn describe(window: HWND, title: String) -> Window {
    let minimized = unsafe { IsIconic(window) }.as_bool();
    Window::new(window.0 as usize as u64, title, process_of(window), bounds(window, minimized), minimized, unsafe { IsZoomed(window) }.as_bool()).with_app(program_of(window))
}

fn bounds(window: HWND, minimized: bool) -> Bounds {
    let mut area = RECT::default();
    if minimized {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(window, &mut placement) }.is_ok() {
            area = placement.rcNormalPosition;
        }
    } else {
        let framed = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            )
        };
        if framed.is_err() {
            let _ = unsafe { GetWindowRect(window, &mut area) };
        }
    }
    Bounds::new(area.left, area.top, area.right - area.left, area.bottom - area.top)
}

#[cfg(test)]
mod tests;
