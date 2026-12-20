use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID, CGDirectDisplayID, CGDisplayBounds,
    CGGetActiveDisplayList, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
};

use super::spaces;
use crate::fullscreen_match::{
    display_is_fullscreen_space, display_of_front, fullscreen_display, pick_front_window, DisplayInfo, WindowInfo,
};

pub use crate::fullscreen_match::{area_shares_display, covers, display_for_area, Area};

const MAX_DISPLAYS: usize = 16;

fn area_from_rect(rect: CGRect) -> Area {
    Area { x: rect.origin.x, y: rect.origin.y, width: rect.size.width, height: rect.size.height }
}

pub fn active_displays() -> Vec<Area> {
    let mut ids: [CGDirectDisplayID; MAX_DISPLAYS] = [0; MAX_DISPLAYS];
    let mut count: u32 = 0;
    let result = unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) };
    if result.0 != 0 {
        return Vec::new();
    }
    ids.iter().take(count as usize).map(|&id| area_from_rect(CGDisplayBounds(id))).collect()
}

fn displays() -> Vec<DisplayInfo> {
    let areas = active_displays();
    if areas.is_empty() {
        return Vec::new();
    }
    let space_states = spaces::fullscreen_displays();
    areas
        .into_iter()
        .map(|area| {
            let display_id = spaces::display_for_rect(area.x, area.y, area.width, area.height);
            let fullscreen_space = display_is_fullscreen_space(&space_states, display_id.as_deref());
            DisplayInfo { area, fullscreen_space }
        })
        .collect()
}

fn display_infos_without_spaces() -> Vec<DisplayInfo> {
    active_displays()
        .into_iter()
        .map(|area| DisplayInfo { area, fullscreen_space: false })
        .collect()
}

pub fn number(info: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i64> {
    info.get(key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn alpha(info: &CFDictionary<CFString, CFType>, key: &CFString) -> f64 {
    info.get(key).and_then(|value| value.downcast_ref::<CFNumber>()?.as_f64()).unwrap_or(1.0)
}

pub fn bounds(info: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<Area> {
    let value = info.get(key)?;
    let dictionary = value.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::default();
    unsafe { CGRectMakeWithDictionaryRepresentation(Some(dictionary), &mut rect) }.then(|| area_from_rect(rect))
}

fn other_windows(own_pid: i64) -> Vec<WindowInfo> {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    let (layer_key, pid_key, bounds_key, alpha_key) =
        unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowBounds, kCGWindowAlpha) };
    list.iter()
        .filter_map(|info| {
            if number(&info, layer_key) != Some(0) {
                return None;
            }
            let pid = number(&info, pid_key)?;
            if pid == own_pid {
                return None;
            }
            Some(WindowInfo { pid, bounds: bounds(&info, bounds_key)?, alpha: alpha(&info, alpha_key) })
        })
        .collect()
}

pub fn front_window_of_others() -> Option<Area> {
    let windows = other_windows(i64::from(std::process::id()));
    pick_front_window(&windows, &display_infos_without_spaces())
}

pub fn display_of_front_window() -> Option<Area> {
    let windows = other_windows(i64::from(std::process::id()));
    display_of_front(&windows, &display_infos_without_spaces())
}

pub fn fullscreen_display_in_front() -> Option<Area> {
    let windows = other_windows(i64::from(std::process::id()));
    fullscreen_display(&windows, &displays())
}
