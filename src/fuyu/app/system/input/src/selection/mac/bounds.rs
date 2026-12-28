use std::{ffi::c_void, ptr};

use fuyu_system_input::selection::Bounds;
use objc2::rc::Retained;
use objc2_foundation::NSString;

use super::{Held, attribute};
use crate::selection::enclosing;

const RECT_VALUE: u32 = 3;

#[repr(C)]
#[derive(Default)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCopyParameterizedAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        parameter: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn AXValueGetValue(value: *const c_void, kind: u32, out: *mut c_void) -> u8;
}

pub(super) fn of_selection(focused: &Held) -> Option<Bounds> {
    let range = attribute(focused, "AXSelectedTextRange")?;
    let name = NSString::from_str("AXBoundsForRange");
    let mut value = ptr::null();
    let error = unsafe {
        AXUIElementCopyParameterizedAttributeValue(
            focused.0,
            Retained::as_ptr(&name).cast(),
            range.0,
            &mut value,
        )
    };
    if error != 0 || value.is_null() {
        return None;
    }
    let value = Held(value);
    let mut area = Area::default();
    if unsafe { AXValueGetValue(value.0, RECT_VALUE, (&raw mut area).cast()) } == 0 {
        return None;
    }
    enclosing(&[area.x, area.y, area.width, area.height])
}
