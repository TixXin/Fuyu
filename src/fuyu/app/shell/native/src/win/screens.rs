use windows::{
    Win32::{
        Foundation::{LPARAM, POINT, RECT},
        Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
        System::Threading::GetCurrentProcessId,
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_SHIFT},
            WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, MONITORINFOF_PRIMARY},
        },
    },
    core::{BOOL, PCWSTR},
};

use crate::screen::{Pixels, Point, Screen, Spot};

pub(super) const PLAIN_DPI: f32 = 96.0;

impl From<RECT> for Pixels {
    fn from(area: RECT) -> Self {
        Self { left: area.left, top: area.top, right: area.right, bottom: area.bottom }
    }
}

unsafe extern "system" fn keep(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) }.push(monitor);
    BOOL(1)
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn lasting_name(device: &[u16; 32]) -> String {
    let mut found = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let known = unsafe { EnumDisplayDevicesW(PCWSTR(device.as_ptr()), 0, &mut found, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool();
    let id = if known { text(&found.DeviceID) } else { String::new() };
    if id.is_empty() { text(device) } else { id }
}

fn describe(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) }.as_bool() {
        return None;
    }
    let (mut across, mut down) = (0, 0);
    let known = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down) }.is_ok();
    Some(Screen {
        id: lasting_name(&info.szDevice),
        area: info.monitorInfo.rcMonitor.into(),
        work: info.monitorInfo.rcWork.into(),
        scale: if known { across as f32 / PLAIN_DPI } else { 1.0 },
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        notch: None,
    })
}

#[must_use]
pub fn screens() -> Vec<Screen> {
    let mut found: Vec<HMONITOR> = Vec::new();
    _ = unsafe { EnumDisplayMonitors(None, None, Some(keep), LPARAM((&raw mut found) as isize)) };
    found.into_iter().filter_map(describe).collect()
}

#[must_use]
pub fn screens_with_backing() -> Vec<(Screen, f64)> {
    screens()
        .into_iter()
        .map(|screen| {
            let scale = f64::from(screen.scale);
            (screen, scale)
        })
        .collect()
}

#[must_use]
pub fn cursor() -> Option<Point> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok().map(|()| Point { x: at.x, y: at.y })
}

#[must_use]
pub fn shift_down() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) < 0 }
}

#[must_use]
pub fn left_button_down() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0 }
}

#[must_use]
pub fn front_spot() -> Option<Spot> {
    unsafe {
        let (front, mut owner, mut area) = (GetForegroundWindow(), 0, RECT::default());
        GetWindowThreadProcessId(front, Some(&mut owner));
        if front.is_invalid() || owner == GetCurrentProcessId() {
            return None;
        }
        GetWindowRect(front, &mut area).ok()?;
        Some(Spot::Over(area.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_its_own_name_and_a_size() {
        let screens = screens();
        for screen in &screens {
            assert!(!screen.id.is_empty() && !screen.area.is_empty() && screen.scale >= 1.0, "{screen:?}");
            assert_eq!(screen.area.overlap(&screen.work), Some(screen.work));
            assert_eq!(screens.iter().filter(|other| other.id == screen.id).count(), 1);
        }
        assert!(screens.is_empty() || screens.iter().filter(|screen| screen.primary).count() == 1);
        for (screen, backing) in screens_with_backing() {
            assert!((backing - f64::from(screen.scale)).abs() < 1e-6);
        }
    }

    #[test]
    fn text_stops_at_the_first_zero() {
        assert_eq!(text(&[0x61, 0x62, 0, 0x63]), "ab");
        assert_eq!(text(&[0x61]), "a");
    }
}
