use fuyu_system_capture::screen::Rect;
use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
        DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    },
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LUID},
    Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO, MONITORINFOEXW},
};

use crate::screen::{hdr::Slice, monitors, shown};

const ADVANCED_COLOR_2: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(15);

#[repr(C)]
struct AdvancedColor2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
    mode: u32,
}

fn header<T>(
    kind: DISPLAYCONFIG_DEVICE_INFO_TYPE,
    adapter: LUID,
    id: u32,
) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind,
        size: size_of::<T>() as u32,
        adapterId: adapter,
        id,
    }
}

fn paths() -> Vec<DISPLAYCONFIG_PATH_INFO> {
    for _ in 0..3 {
        let (mut paths, mut modes) = (0u32, 0u32);
        let sized =
            unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
        if sized != ERROR_SUCCESS || paths == 0 {
            break;
        }
        let mut found = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut settings = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths,
                found.as_mut_ptr(),
                &mut modes,
                settings.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_SUCCESS {
            found.truncate(paths as usize);
            return found;
        }
        if status != ERROR_INSUFFICIENT_BUFFER {
            break;
        }
    }
    Vec::new()
}

fn trimmed(name: &[u16]) -> &[u16] {
    let end = name
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(name.len());
    &name[..end]
}

fn drives(path: &DISPLAYCONFIG_PATH_INFO, device: &[u16]) -> bool {
    let source = &path.sourceInfo;
    let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            source.adapterId,
            source.id,
        ),
        ..Default::default()
    };
    let answered = unsafe { DisplayConfigGetDeviceInfo(&mut name.header) };
    answered == 0 && trimmed(&name.viewGdiDeviceName) == trimmed(device)
}

fn hdr_on(path: &DISPLAYCONFIG_PATH_INFO) -> bool {
    let target = &path.targetInfo;
    let mut newer = AdvancedColor2 {
        header: header::<AdvancedColor2>(ADVANCED_COLOR_2, target.adapterId, target.id),
        flags: 0,
        encoding: 0,
        bits: 0,
        mode: 0,
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut newer.header) } == 0 {
        return newer.flags & 0b0010 != 0 && newer.mode == 2;
    }
    let mut older = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
        header: header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(
            DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
            target.adapterId,
            target.id,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut older.header) } != 0 {
        return false;
    }
    (unsafe { older.Anonymous.value } & 0b1110) == 0b0010
}

fn white(path: &DISPLAYCONFIG_PATH_INFO) -> f32 {
    let target = &path.targetInfo;
    let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            target.adapterId,
            target.id,
        ),
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut level.header) } != 0 {
        return 1.0;
    }
    (level.SDRWhiteLevel as f32 / 1000.0).max(1.0)
}

fn device(monitor: HMONITOR) -> Option<(Rect, [u16; 32])> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let base = (&raw mut info).cast::<MONITORINFO>();
    if !unsafe { GetMonitorInfoW(monitor, base) }.as_bool() {
        return None;
    }
    Some((shown::rect(info.monitorInfo.rcMonitor)?, info.szDevice))
}

fn scale(device: &[u16], paths: &[DISPLAYCONFIG_PATH_INFO]) -> Option<f32> {
    let path = paths.iter().find(|path| drives(path, device))?;
    hdr_on(path).then(|| white(path))
}

pub fn bounds(monitor: HMONITOR) -> Option<Rect> {
    device(monitor).map(|(area, _)| area)
}

pub fn of(monitor: HMONITOR) -> Option<f32> {
    scale(&device(monitor)?.1, &paths())
}

pub fn displays() -> Vec<Slice> {
    let paths = paths();
    monitors::handles()
        .into_iter()
        .filter_map(device)
        .map(|(area, name)| Slice {
            area,
            white: scale(&name, &paths),
        })
        .collect()
}
