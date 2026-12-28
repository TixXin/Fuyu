use std::{ffi::c_void, time::Duration};

use fuyu_system_input::pointer::PointerAt;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSEvent;

use super::Mouse;

const COMBINED_SESSION_STATE: i32 = 0;
const LEFT_BUTTON: u32 = 0;

#[repr(C)]
struct Place {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *const c_void;
    fn CGEventGetLocation(event: *const c_void) -> Place;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
}

pub struct System;

impl Mouse for System {
    fn read(&self) -> Option<PointerAt> {
        let event = unsafe { CGEventCreate(std::ptr::null()) };
        if event.is_null() {
            return None;
        }
        let at = unsafe { CGEventGetLocation(event) };
        unsafe { CFRelease(event) };
        let down = unsafe { CGEventSourceButtonState(COMBINED_SESSION_STATE, LEFT_BUTTON) };
        Some(PointerAt::new(at.x.floor() as i32, at.y.floor() as i32).with_left_down(down))
    }

    fn double_click(&self) -> Duration {
        let seconds = autoreleasepool(|_| NSEvent::doubleClickInterval());
        Duration::from_secs_f64(seconds.clamp(0.1, 5.0))
    }
}
