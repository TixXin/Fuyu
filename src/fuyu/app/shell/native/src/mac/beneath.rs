use std::{ffi::c_void, ptr::NonNull};

use objc2_app_kit::{NSWindow, NSWindowOrderingMode};
use objc2_core_foundation::{CFArray, CFRetained};

use super::fullscreen::one_window;
use crate::screen::Pixels;

const ON_SCREEN_BELOW: u32 = 1 << 2;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCreate(options: u32, beside: u32) -> Option<NonNull<CFArray>>;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(list: *const CFArray) -> isize;
    fn CFArrayGetValueAtIndex(list: *const CFArray, at: isize) -> *const c_void;
}

fn right_below(own: u32) -> Option<u32> {
    let list = unsafe { CFRetained::from_raw(CGWindowListCreate(ON_SCREEN_BELOW, own)?) };
    let first = unsafe { (CFArrayGetCount(&*list) > 0).then(|| CFArrayGetValueAtIndex(&*list, 0)) }?;
    u32::try_from(first as usize).ok()
}

#[must_use]
pub fn window_at(id: u64) -> Option<Pixels> {
    one_window(u32::try_from(id).ok()?)
}

pub(super) fn sit_over(window: &NSWindow, id: u64) {
    let (Ok(own), Ok(target)) = (u32::try_from(window.windowNumber()), u32::try_from(id)) else { return };
    if right_below(own) != Some(target) {
        window.orderWindow_relativeTo(NSWindowOrderingMode::Above, target as isize);
    }
}
