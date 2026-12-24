use fuyu_system_capture::screen::{Display, Rect};
use windows::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::MONITORINFOF_PRIMARY,
        },
    },
    core::BOOL,
};

const BASE_DPI: f32 = 96.0;

fn rect(rect: RECT) -> Rect {
    Rect {
        x: rect.left,
        y: rect.top,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    }
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL(1)
}

pub fn handles() -> Vec<HMONITOR> {
    let mut screens: Vec<HMONITOR> = Vec::new();
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut screens as isize))
    };
    screens
}

fn describe(screen: HMONITOR) -> Option<Display> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let base = (&raw mut info).cast::<MONITORINFO>();
    if !unsafe { GetMonitorInfoW(screen, base) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    let scale = unsafe { GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) }
        .map_or(1.0, |()| dpi_x as f32 / BASE_DPI);
    let name_length = info
        .szDevice
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szDevice.len());
    Some(Display {
        id: String::from_utf16_lossy(&info.szDevice[..name_length]),
        bounds: rect(info.monitorInfo.rcMonitor),
        work_area: rect(info.monitorInfo.rcWork),
        scale,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

pub fn list() -> Vec<Display> {
    handles().into_iter().filter_map(describe).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_becomes_a_position_and_a_size() {
        let area = rect(RECT {
            left: -1920,
            top: 100,
            right: 0,
            bottom: 1180,
        });
        assert_eq!(
            (area.x, area.y, area.width, area.height),
            (-1920, 100, 1920, 1080)
        );
    }
}
