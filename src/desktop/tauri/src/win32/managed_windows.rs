use std::{
    collections::HashMap,
    mem::size_of,
    sync::{Mutex, PoisonError},
};

use windows::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::{
                IsWindow, SetWindowPos, MONITORINFOF_PRIMARY, ShowWindow, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SW_MINIMIZE, SW_RESTORE,
            },
        },
    },
};

use crate::plugin_kernel::windows_manage_layout::{ManagedRect, NativeDisplay, NativeWindowInfo};

use super::{dwm, file_version, process, window};

const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
];
const BASE_DPI: f64 = 96.0;
const MIN_EDGE: i32 = 8;

#[repr(C)]
struct MonitorInfoEx {
    base: MONITORINFO,
    device: [u16; 32],
}

static APP_NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn handle(id: u64) -> HWND {
    HWND(id as usize as *mut core::ffi::c_void)
}

fn to_rect(rect: RECT) -> ManagedRect {
    ManagedRect::new(
        f64::from(rect.left),
        f64::from(rect.top),
        f64::from(rect.right - rect.left),
        f64::from(rect.bottom - rect.top),
    )
}

fn text_of(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

unsafe extern "system" fn collect_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL(1)
}

fn describe_monitor(monitor: HMONITOR) -> Option<NativeDisplay> {
    let mut info = MonitorInfoEx {
        base: MONITORINFO { cbSize: size_of::<MonitorInfoEx>() as u32, ..Default::default() },
        device: [0; 32],
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info.base) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
    let dpi = match unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } {
        Ok(()) if dpi_x > 0 => f64::from(dpi_x),
        _ => BASE_DPI,
    };
    let scale = dpi / BASE_DPI;
    Some(NativeDisplay {
        id: text_of(&info.device),
        bounds: to_rect(info.base.rcMonitor),
        work: to_rect(info.base.rcWork),
        scale,
        unit: scale,
        primary: info.base.dwFlags & MONITORINFOF_PRIMARY != 0,
        origin: (0.0, 0.0),
    })
}

pub(crate) fn displays() -> Vec<NativeDisplay> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe {
        EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut handles as *mut Vec<HMONITOR> as isize))
    };
    handles.into_iter().filter_map(describe_monitor).collect()
}

pub(crate) fn os_ready() -> bool {
    true
}

fn exe_stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let lowered = name.to_lowercase();
    lowered.strip_suffix(".exe").map_or_else(|| name.to_owned(), |_| name[..name.len() - 4].to_owned())
}

fn app_name(exe: &str) -> String {
    if exe.is_empty() {
        return String::new();
    }
    let mut cache = APP_NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(name) = cache.get(exe) {
        return name.clone();
    }
    let name = file_version::description(exe)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| exe_stem(exe));
    cache.insert(exe.to_owned(), name.clone());
    name
}

fn visible_frame(hwnd: HWND) -> Option<RECT> {
    if window::is_minimized(hwnd) {
        return window::normal_position(hwnd);
    }
    dwm::frame_bounds(hwnd).or_else(|| window::window_rect(hwnd))
}

fn describe(hwnd: HWND, foreground: HWND) -> Option<NativeWindowInfo> {
    if !window::is_visible(hwnd) || window::has_owner(hwnd) || window::is_cloaked(hwnd) {
        return None;
    }
    if SHELL_CLASSES.contains(&window::class_name(hwnd).as_str()) {
        return None;
    }
    let title = window::window_text(hwnd, 512);
    if title.trim().is_empty() || window::is_tool_or_no_activate(hwnd) {
        return None;
    }
    let rect = visible_frame(hwnd)?;
    if rect.right - rect.left < MIN_EDGE || rect.bottom - rect.top < MIN_EDGE {
        return None;
    }
    let pid = process::window_process_id(hwnd);
    let exe = process::image_path(pid).unwrap_or_default();
    Some(NativeWindowInfo {
        id: hwnd.0 as usize as u64,
        pid,
        app: app_name(&exe),
        exe,
        title,
        frame: to_rect(rect),
        focused: hwnd == foreground,
        minimized: window::is_minimized(hwnd),
        maximized: window::is_maximized(hwnd),
    })
}

pub(crate) fn windows(include_minimized: bool) -> Vec<NativeWindowInfo> {
    let foreground = window::foreground_window();
    let mut found = Vec::new();
    let _ = window::for_each_top_level_window(|hwnd| {
        if !include_minimized && window::is_minimized(hwnd) {
            return;
        }
        if let Some(info) = describe(hwnd, foreground) {
            found.push(info);
        }
    });
    found
}

fn live(id: u64) -> Option<HWND> {
    let hwnd = handle(id);
    (id != 0 && unsafe { IsWindow(Some(hwnd)) }.as_bool()).then_some(hwnd)
}

pub(crate) fn window(id: u64) -> Option<NativeWindowInfo> {
    describe(live(id)?, window::foreground_window())
}

pub(crate) fn focus(id: u64) -> Result<(), String> {
    let hwnd = live(id).ok_or_else(|| "The window is gone.".to_owned())?;
    if window::force_foreground(hwnd) {
        Ok(())
    } else {
        Err("Windows did not let Fuyu bring that window to the front.".to_owned())
    }
}

pub(crate) fn minimize(id: u64) -> Result<(), String> {
    let hwnd = live(id).ok_or_else(|| "The window is gone.".to_owned())?;
    let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
    if window::is_minimized(hwnd) {
        Ok(())
    } else {
        Err("Windows did not minimize that window.".to_owned())
    }
}

pub(crate) fn set_frame(id: u64, frame: ManagedRect) -> Result<(), String> {
    let hwnd = live(id).ok_or_else(|| "The window is gone.".to_owned())?;
    if window::is_minimized(hwnd) || window::is_maximized(hwnd) {
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
    let outer = window::window_rect(hwnd).ok_or_else(|| "Could not read the window position.".to_owned())?;
    let visible = dwm::frame_bounds(hwnd).unwrap_or(outer);
    let left = visible.left - outer.left;
    let top = visible.top - outer.top;
    let right = outer.right - visible.right;
    let bottom = outer.bottom - visible.bottom;
    let x = frame.x.round() as i32 - left;
    let y = frame.y.round() as i32 - top;
    let width = frame.width.round() as i32 + left + right;
    let height = frame.height.round() as i32 + top + bottom;
    unsafe {
        SetWindowPos(hwnd, None, x, y, width.max(1), height.max(1), SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE)
    }
    .map_err(|error| format!("Windows refused to move that window: {error}"))
}
