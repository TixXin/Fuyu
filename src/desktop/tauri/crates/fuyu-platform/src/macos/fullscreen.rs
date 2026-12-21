use std::{
    sync::{mpsc, Mutex, PoisonError},
    time::Duration,
};

use dispatch2::DispatchQueue;
use objc2::{
    msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject},
    MainThreadMarker,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID, CGDirectDisplayID, CGDisplayBounds,
    CGGetActiveDisplayList, CGMainDisplayID, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
    CGWindowListOption,
};
use objc2_foundation::NSString;

use super::spaces;
use crate::fullscreen_match::{
    display_is_fullscreen_space, display_of_front, front_window_is_maximized as match_front_maximized,
    fullscreen_display, ns_visible_to_cg_area, pick_front_window, DisplayInfo, WindowInfo, WorkDisplay,
};

pub use crate::fullscreen_match::{area_shares_display, covers, display_for_area, Area};

const MAX_DISPLAYS: usize = 16;
const MAIN_THREAD_WAIT: Duration = Duration::from_millis(100);

static LAST_WORK_AREAS: Mutex<Vec<(u32, Area)>> = Mutex::new(Vec::new());

fn area_from_rect(rect: CGRect) -> Area {
    Area { x: rect.origin.x, y: rect.origin.y, width: rect.size.width, height: rect.size.height }
}

fn active_display_ids() -> Vec<CGDirectDisplayID> {
    let mut ids: [CGDirectDisplayID; MAX_DISPLAYS] = [0; MAX_DISPLAYS];
    let mut count: u32 = 0;
    let result = unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) };
    if result.0 != 0 {
        return Vec::new();
    }
    ids.into_iter().take(count as usize).collect()
}

pub fn active_displays() -> Vec<Area> {
    active_display_ids().into_iter().map(|id| area_from_rect(CGDisplayBounds(id))).collect()
}

fn read_work_areas_on_main(_marker: MainThreadMarker) -> Vec<(u32, Area)> {
    autoreleasepool(|_| {
        let mut found = Vec::new();
        let Some(class) = AnyClass::get(c"NSScreen") else {
            return found;
        };
        let screens: Option<Retained<AnyObject>> = unsafe { msg_send![class, screens] };
        let Some(screens) = screens else {
            return found;
        };
        let count: usize = unsafe { msg_send![&*screens, count] };
        let main_height = CGDisplayBounds(CGMainDisplayID()).size.height;
        let key = NSString::from_str("NSScreenNumber");
        for index in 0..count {
            let screen: Option<Retained<AnyObject>> = unsafe { msg_send![&*screens, objectAtIndex: index] };
            let Some(screen) = screen else { continue };
            let description: Option<Retained<AnyObject>> = unsafe { msg_send![&*screen, deviceDescription] };
            let Some(description) = description else { continue };
            let value: Option<Retained<AnyObject>> = unsafe { msg_send![&*description, objectForKey: &*key] };
            let Some(value) = value else { continue };
            let id: u32 = unsafe { msg_send![&*value, unsignedIntValue] };
            let visible: CGRect = unsafe { msg_send![&*screen, visibleFrame] };
            let work = ns_visible_to_cg_area(
                visible.origin.x,
                visible.origin.y,
                visible.size.width,
                visible.size.height,
                main_height,
            );
            found.push((id, work));
        }
        found
    })
}

fn cached_work_areas() -> Vec<(u32, Area)> {
    let fresh = match MainThreadMarker::new() {
        Some(marker) => Some(read_work_areas_on_main(marker)),
        None => {
            let (sender, receiver) = mpsc::channel();
            DispatchQueue::main().exec_async(move || {
                if let Some(marker) = MainThreadMarker::new() {
                    let _ = sender.send(read_work_areas_on_main(marker));
                }
            });
            receiver.recv_timeout(MAIN_THREAD_WAIT).ok()
        }
    };
    let mut last = LAST_WORK_AREAS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(fresh) = fresh {
        *last = fresh;
    }
    last.clone()
}

fn work_displays() -> Vec<WorkDisplay> {
    let ids = active_display_ids();
    if ids.is_empty() {
        return Vec::new();
    }
    let work_areas = cached_work_areas();
    ids.into_iter()
        .map(|id| {
            let display = area_from_rect(CGDisplayBounds(id));
            let work = work_areas
                .iter()
                .find(|&&(entry_id, _)| entry_id == id)
                .map_or(display, |&(_, area)| area);
            WorkDisplay { display, work }
        })
        .collect()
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

pub fn front_window_is_maximized(pid: i64) -> bool {
    let windows = other_windows(i64::from(std::process::id()));
    match_front_maximized(&windows, pid, &work_displays())
}
