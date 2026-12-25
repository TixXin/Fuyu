use std::{
    collections::VecDeque,
    ffi::{CStr, c_char, c_void},
    time::{Duration, Instant},
};

use fuyu_system_capture::screen::Rect;

use super::{INCLUDING_WINDOW, Owned, Ref, window_entries};
use crate::screen::mac::{CGRect, rect_from_cg};

const UTF8: u32 = 0x0800_0100;
const MESSAGING_TIMEOUT: f32 = 0.15;
const WINDOW_BUDGET: Duration = Duration::from_millis(500);
const MATCH_TOLERANCE: f64 = 2.0;
const MIN_CONTROL_SIDE: f64 = 4.0;
const AX_VALUE_POINT: u32 = 1;
const AX_VALUE_SIZE: u32 = 2;
const AX_VALUE_RECT: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(object: Ref) -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: Ref, attribute: Ref, value: *mut Ref) -> i32;
    fn _AXUIElementGetWindow(element: Ref, window: *mut u32) -> i32;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> u8;
}

pub(super) fn is_ax_value(value: Ref) -> bool {
    !value.is_null() && unsafe { CFGetTypeID(value) == AXValueGetTypeID() }
}

fn attribute(element: Ref, name: &CStr) -> Option<Owned> {
    let key = Owned(unsafe { CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8) });
    if key.0.is_null() {
        return None;
    }
    let mut out: Ref = std::ptr::null();
    let status = unsafe { AXUIElementCopyAttributeValue(element, key.0, &raw mut out) };
    (status == 0 && !out.is_null()).then_some(Owned(out))
}

fn array_elements(element: Ref, name: &CStr) -> Vec<Owned> {
    let Some(list) = attribute(element, name) else {
        return Vec::new();
    };
    if unsafe { CFGetTypeID(list.0) != CFArrayGetTypeID() } {
        return Vec::new();
    }
    let count = unsafe { CFArrayGetCount(list.0) };
    (0..count)
        .filter_map(|index| {
            let item = unsafe { CFArrayGetValueAtIndex(list.0, index) };
            Owned::retain(item)
        })
        .collect()
}

fn ax_value<T: Default>(element: Ref, name: &CStr, kind: u32) -> Option<T> {
    let held = attribute(element, name)?;
    if !is_ax_value(held.0) {
        return None;
    }
    let mut out = T::default();
    let ok = unsafe { AXValueGetValue(held.0, kind, (&raw mut out).cast()) };
    (ok != 0).then_some(out)
}

fn element_frame(element: Ref) -> Option<CGRect> {
    if let Some(rect) = ax_value::<CGRect>(element, c"AXFrame", AX_VALUE_RECT) {
        return Some(rect);
    }
    let origin = ax_value::<CGPoint>(element, c"AXPosition", AX_VALUE_POINT)?;
    let size = ax_value::<CGSize>(element, c"AXSize", AX_VALUE_SIZE)?;
    Some(CGRect {
        x: origin.x,
        y: origin.y,
        width: size.width,
        height: size.height,
    })
}

fn element_window_id(element: Ref) -> Option<u32> {
    let mut number = 0u32;
    let status = unsafe { _AXUIElementGetWindow(element, &raw mut number) };
    (status == 0 && number != 0).then_some(number)
}

pub(super) fn same_area(a: CGRect, b: CGRect) -> bool {
    let close = |left: f64, right: f64| (left - right).abs() <= MATCH_TOLERANCE;
    close(a.x, b.x) && close(a.y, b.y) && close(a.width, b.width) && close(a.height, b.height)
}

pub(super) fn overlaps_area(a: CGRect, b: CGRect) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && a.x < b.x + b.width
        && b.x < a.x + a.width
        && a.y < b.y + b.height
        && b.y < a.y + a.height
}

pub(super) fn filter_control(frame: CGRect, window: CGRect) -> Option<Option<Rect>> {
    if !overlaps_area(frame, window) {
        return None;
    }
    if frame.width >= MIN_CONTROL_SIDE
        && frame.height >= MIN_CONTROL_SIDE
        && !same_area(frame, window)
    {
        let rect = rect_from_cg(frame);
        if rect.width > 0 && rect.height > 0 {
            return Some(Some(rect));
        }
    }
    Some(None)
}

fn find_root(app: Ref, window_id: u32, window_area: CGRect) -> Option<Owned> {
    let mut windows = array_elements(app, c"AXWindows");
    if let Some(exact) = windows
        .iter()
        .position(|candidate| element_window_id(candidate.0) == Some(window_id))
    {
        return Some(windows.swap_remove(exact));
    }
    windows
        .into_iter()
        .find(|candidate| element_frame(candidate.0).is_some_and(|frame| same_area(frame, window_area)))
}

pub(super) fn parts(window: &str, limit: usize) -> Vec<Rect> {
    if limit == 0 || unsafe { AXIsProcessTrusted() } == 0 {
        return Vec::new();
    }
    let Ok(window_id) = window.parse::<u32>() else {
        return Vec::new();
    };
    if window_id == 0 {
        return Vec::new();
    }
    let Some(entry) = window_entries(INCLUDING_WINDOW, window_id)
        .into_iter()
        .find(|entry| entry.id == window_id && entry.pid > 0)
    else {
        return Vec::new();
    };
    let app = Owned(unsafe { AXUIElementCreateApplication(entry.pid) });
    if app.0.is_null() {
        return Vec::new();
    }
    unsafe { AXUIElementSetMessagingTimeout(app.0, MESSAGING_TIMEOUT) };
    let deadline = Instant::now() + WINDOW_BUDGET;
    let Some(root) = find_root(app.0, window_id, entry.area) else {
        return Vec::new();
    };
    let mut frames = Vec::new();
    let mut queue: VecDeque<Owned> = array_elements(root.0, c"AXChildren").into();
    while let Some(element) = queue.pop_front() {
        if frames.len() >= limit || Instant::now() >= deadline {
            break;
        }
        if let Some(frame) = element_frame(element.0) {
            match filter_control(frame, entry.area) {
                None => continue,
                Some(Some(rect)) => frames.push(rect),
                Some(None) => {}
            }
        }
        queue.extend(array_elements(element.0, c"AXChildren"));
    }
    frames
}
