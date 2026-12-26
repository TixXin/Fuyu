use std::{thread, time::Duration};

use app_system_base::{Error, OsResultExt, Result};
use fuyu_system_desktop::windows::Bounds;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
        WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetWindowPlacement, GetWindowRect, IsHungAppWindow, IsIconic,
            IsWindow, IsZoomed, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
            SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
        },
    },
};

use super::{DESKTOP_CLASSES, SHELL_PARTS, bounds as bounds_of, class};

const TRIES: usize = 6;
const SETTLE: Duration = Duration::from_millis(15);
const WIDEST_BORDER: i32 = 64;

struct Dpi(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);

impl Dpi {
    fn physical() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for Dpi {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

pub(super) fn place(window: HWND, wanted: Bounds) -> Result<Bounds> {
    let _physical = Dpi::physical();
    let class = class(window);
    if unsafe { GetAncestor(window, GA_ROOT) } != window
        || DESKTOP_CLASSES.contains(&class.as_str())
        || SHELL_PARTS.contains(&class.as_str())
    {
        return Err(Error::failed("that is not a window of a program"));
    }
    if unsafe { IsHungAppWindow(window) }.as_bool() {
        return Err(Error::failed("the program does not answer"));
    }
    restore(window)?;
    let mut before = None;
    for turn in 0..TRIES {
        let (outer, frame) = (outer(window)?, bounds_of(window, false));
        if frame == wanted {
            return Ok(frame);
        }
        if turn > 1 && before == Some(frame) {
            return Ok(frame);
        }
        before = Some(frame);
        let target = with_borders(wanted, outer, frame);
        unsafe {
            SetWindowPos(
                window,
                None,
                target.x,
                target.y,
                target.width,
                target.height,
                SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
            )
        }
        .os()?;
        if bounds_of(window, false) != wanted {
            thread::sleep(SETTLE);
        }
    }
    Ok(bounds_of(window, false))
}

fn restore(window: HWND) -> Result<()> {
    let changed = || unsafe { IsIconic(window).as_bool() || IsZoomed(window).as_bool() };
    if !changed() {
        return Ok(());
    }
    let mut placement =
        WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let _ = unsafe { GetWindowPlacement(window, &mut placement) };
    let twice = placement.flags.contains(WPF_RESTORETOMAXIMIZED);
    for how in [SW_SHOWNOACTIVATE, SW_SHOWNOACTIVATE, SW_RESTORE, SW_RESTORE] {
        let _ = unsafe { ShowWindow(window, how) };
        if !changed() {
            return Ok(());
        }
        if !twice {
            thread::sleep(SETTLE);
        }
    }
    if unsafe { IsWindow(Some(window)) }.as_bool() {
        Err(Error::failed("the program did not restore its window"))
    } else {
        Err(Error::gone("the window closed"))
    }
}

fn outer(window: HWND) -> Result<Bounds> {
    let mut area = RECT::default();
    unsafe { GetWindowRect(window, &mut area) }
        .map_err(|_| Error::gone("the window closed"))?;
    Ok(Bounds {
        x: area.left,
        y: area.top,
        width: area.right - area.left,
        height: area.bottom - area.top,
    })
}

pub(super) fn with_borders(wanted: Bounds, outer: Bounds, frame: Bounds) -> Bounds {
    let left = frame.x - outer.x;
    let top = frame.y - outer.y;
    let right = outer.width - frame.width - left;
    let bottom = outer.height - frame.height - top;
    if [left, top, right, bottom].iter().any(|side| side.abs() > WIDEST_BORDER) {
        return wanted;
    }
    Bounds {
        x: wanted.x - left,
        y: wanted.y - top,
        width: (wanted.width + left + right).max(1),
        height: (wanted.height + top + bottom).max(1),
    }
}
