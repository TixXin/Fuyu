use std::mem::size_of;

use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL,
        },
    },
};

use crate::screenshot::hdr::{
    display_abi::{
        nul_trimmed, DeviceInfoHeader, GetAdvancedColorInfo, GetAdvancedColorInfo2, Luid, ModeInfo, PathInfo,
        SdrWhiteLevel, SourceDeviceName, ERROR_INSUFFICIENT_BUFFER, INFO_GET_ADVANCED_COLOR_INFO,
        INFO_GET_ADVANCED_COLOR_INFO_2, INFO_GET_SDR_WHITE_LEVEL, INFO_GET_SOURCE_NAME, QDC_ONLY_ACTIVE_PATHS,
    },
    is_hdr_color_info, is_hdr_color_info_v2, sdr_white_scale, MonitorHdrSlice,
};

#[repr(C)]
struct MonitorInfoEx {
    base: MONITORINFO,
    device: [u16; 32],
}

#[link(name = "user32")]
extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, num_paths: *mut u32, num_modes: *mut u32) -> i32;
    fn QueryDisplayConfig(
        flags: u32,
        num_paths: *mut u32,
        paths: *mut PathInfo,
        num_modes: *mut u32,
        modes: *mut ModeInfo,
        topology_id: *mut u32,
    ) -> i32;
    fn DisplayConfigGetDeviceInfo(packet: *mut DeviceInfoHeader) -> i32;
}

fn monitor_info_ex(monitor: HMONITOR) -> Option<(RECT, [u16; 32])> {
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MonitorInfoEx {
        base: MONITORINFO { cbSize: size_of::<MonitorInfoEx>() as u32, ..Default::default() },
        device: [0; 32],
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info.base) }.as_bool() {
        return None;
    }
    Some((info.base.rcMonitor, info.device))
}

fn active_paths() -> Vec<PathInfo> {
    for _ in 0..3 {
        let (mut path_count, mut mode_count) = (0u32, 0u32);
        if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) } != 0 {
            return Vec::new();
        }
        if path_count == 0 {
            return Vec::new();
        }
        let mut paths = vec![PathInfo::default(); path_count as usize];
        let mut modes = vec![ModeInfo::default(); mode_count as usize];
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if status == 0 {
            paths.truncate(path_count as usize);
            return paths;
        }
        if status != ERROR_INSUFFICIENT_BUFFER {
            return Vec::new();
        }
    }
    Vec::new()
}

fn source_device_matches(adapter_id: Luid, id: u32, wanted: &[u16]) -> bool {
    let wanted = nul_trimmed(wanted);
    if wanted.is_empty() {
        return false;
    }
    let mut packet = SourceDeviceName {
        header: DeviceInfoHeader {
            info_type: INFO_GET_SOURCE_NAME,
            size: size_of::<SourceDeviceName>() as u32,
            adapter_id,
            id,
        },
        view_gdi_device_name: [0; 32],
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut packet.header) } != 0 {
        return false;
    }
    nul_trimmed(&packet.view_gdi_device_name) == wanted
}

fn target_hdr_enabled(adapter_id: Luid, id: u32) -> bool {
    let mut info2 = GetAdvancedColorInfo2 {
        header: DeviceInfoHeader {
            info_type: INFO_GET_ADVANCED_COLOR_INFO_2,
            size: size_of::<GetAdvancedColorInfo2>() as u32,
            adapter_id,
            id,
        },
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info2.header) } == 0 {
        return is_hdr_color_info_v2(info2.value, info2.active_color_mode);
    }
    let mut info = GetAdvancedColorInfo {
        header: DeviceInfoHeader {
            info_type: INFO_GET_ADVANCED_COLOR_INFO,
            size: size_of::<GetAdvancedColorInfo>() as u32,
            adapter_id,
            id,
        },
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } != 0 {
        return false;
    }
    is_hdr_color_info(info.value)
}

fn target_sdr_white_scale(adapter_id: Luid, id: u32) -> f32 {
    let mut white = SdrWhiteLevel {
        header: DeviceInfoHeader {
            info_type: INFO_GET_SDR_WHITE_LEVEL,
            size: size_of::<SdrWhiteLevel>() as u32,
            adapter_id,
            id,
        },
        sdr_white_level: 0,
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut white.header) } != 0 {
        return 1.0;
    }
    sdr_white_scale(white.sdr_white_level)
}

fn device_hdr_white_scale(device: &[u16], paths: &[PathInfo]) -> Option<f32> {
    paths.iter().find_map(|path| {
        if !source_device_matches(path.source_info.adapter_id, path.source_info.id, device) {
            return None;
        }
        if !target_hdr_enabled(path.target_info.adapter_id, path.target_info.id) {
            return None;
        }
        Some(target_sdr_white_scale(path.target_info.adapter_id, path.target_info.id))
    })
}

fn monitor_hdr_white_scale(monitor: HMONITOR) -> Option<f32> {
    let (_, device) = monitor_info_ex(monitor)?;
    let paths = active_paths();
    device_hdr_white_scale(&device, &paths)
}

pub(crate) fn rect_hdr_white_scale(x: i32, y: i32, width: u32, height: u32) -> Option<f32> {
    let centre = POINT { x: x.saturating_add((width / 2) as i32), y: y.saturating_add((height / 2) as i32) };
    let monitor = unsafe { MonitorFromPoint(centre, MONITOR_DEFAULTTONULL) };
    monitor_hdr_white_scale(monitor)
}

pub(crate) fn window_hdr_white_scale(hwnd: HWND) -> Option<f32> {
    if hwnd.is_invalid() {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    monitor_hdr_white_scale(monitor)
}

unsafe extern "system" fn collect_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL(1)
}

pub(crate) fn monitors_in_rect(x: i32, y: i32, width: u32, height: u32) -> Vec<MonitorHdrSlice> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let right = x.saturating_add_unsigned(width);
    let bottom = y.saturating_add_unsigned(height);
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut handles as *mut Vec<HMONITOR> as isize))
    };
    if handles.is_empty() {
        return Vec::new();
    }
    let paths = active_paths();
    handles
        .into_iter()
        .filter_map(|handle| {
            let (rect, device) = monitor_info_ex(handle)?;
            if rect.left >= right || x >= rect.right || rect.top >= bottom || y >= rect.bottom {
                return None;
            }
            Some(MonitorHdrSlice {
                rect: (rect.left, rect.top, rect.right, rect.bottom),
                white_scale: device_hdr_white_scale(&device, &paths),
            })
        })
        .collect()
}
