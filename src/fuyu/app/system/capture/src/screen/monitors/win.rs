use fuyu_system_capture::screen::{Display, Rect};
use windows::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Gdi::{
            DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC,
            HMONITOR, MONITORINFO, MONITORINFOEXW,
        },
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY},
        },
    },
    core::{BOOL, PCWSTR},
};

const BASE_DPI: f32 = 96.0;

fn rect(rect: RECT) -> Rect {
    Rect::new(rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top)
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

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&unit| unit == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn lasting_name(device: &[u16; 32]) -> String {
    let mut found = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let known = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(device.as_ptr()),
            0,
            &mut found,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
    }
    .as_bool();
    let id = if known {
        text(&found.DeviceID)
    } else {
        String::new()
    };
    if id.is_empty() { text(device) } else { id }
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
    Some(Display::new(
        lasting_name(&info.szDevice),
        rect(info.monitorInfo.rcMonitor),
        rect(info.monitorInfo.rcWork),
        scale,
        info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    ))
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

    #[test]
    fn lasting_name_falls_back_to_device_text_when_unregistered() {
        assert_eq!(text(&[0x61, 0x62, 0, 0x63]), "ab");
        let mut fake = [0u16; 32];
        for (slot, unit) in fake.iter_mut().zip(r"\\.\DISPLAY99".encode_utf16()) {
            *slot = unit;
        }
        assert_eq!(lasting_name(&fake), r"\\.\DISPLAY99");
    }
}
