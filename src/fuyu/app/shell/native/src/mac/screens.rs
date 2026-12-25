use std::{ffi::c_void, ptr::NonNull};

use objc2::{MainThreadMarker, available};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSScreen};
use objc2_core_foundation::{CFRetained, CFUUID, CGPoint};
use objc2_foundation::{NSPoint, NSRect};

use crate::{
    rules::mac::{from_cocoa_point, from_cocoa_rect, from_quartz_point, notch_from_areas},
    screen::{Pixels, Point, Screen, Spot},
};

const COMBINED_SESSION: i32 = 0;
const LEFT_MOUSE_BUTTON: u32 = 0;
const SHIFT_MASK: u64 = 0x0002_0000;

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> Option<NonNull<CFUUID>>;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

pub(super) fn ground(marker: MainThreadMarker) -> f64 {
    NSScreen::screens(marker).firstObject().map_or(0.0, |screen| screen.frame().size.height)
}

pub(super) fn from_system(rect: NSRect, ground: f64) -> Pixels {
    from_cocoa_rect(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height, ground)
}

pub(super) fn point_from_system(at: NSPoint, ground: f64) -> Point {
    from_cocoa_point(at.x, at.y, ground)
}

fn quartz_cursor() -> Option<Point> {
    let event = unsafe { CGEventCreate(std::ptr::null()) };
    if event.is_null() {
        return None;
    }
    let at = unsafe { CGEventGetLocation(event) };
    unsafe { CFRelease(event) };
    (at.x.is_finite() && at.y.is_finite()).then(|| from_quartz_point(at.x, at.y))
}

fn name(display: u32) -> String {
    let found = unsafe { CGDisplayCreateUUIDFromDisplayID(display) }.map(|found| unsafe { CFRetained::from_raw(found) });
    let written = found.and_then(|found| CFUUID::new_string(None, Some(&found)));
    written.map_or_else(|| format!("display-{display}"), |written| written.to_string())
}

fn notch(screen: &NSScreen, area: Pixels) -> Option<Pixels> {
    if !available!(macos = 12.0) {
        return None;
    }
    let (left, right) = (screen.auxiliaryTopLeftArea(), screen.auxiliaryTopRightArea());
    let aux_height = left.size.height.min(right.size.height);
    notch_from_areas(area.top, screen.safeAreaInsets().top, left.origin.x, left.size.width, right.origin.x, right.size.width, aux_height)
}

#[must_use]
pub fn screens() -> Vec<Screen> {
    let Some(marker) = MainThreadMarker::new() else { return Vec::new() };
    let ground = ground(marker);
    let read = |(at, screen): (usize, objc2::rc::Retained<NSScreen>)| {
        let area = from_system(screen.frame(), ground);
        Screen {
            id: name(screen.CGDirectDisplayID()),
            area,
            work: from_system(screen.visibleFrame(), ground),
            scale: 1.0,
            primary: at == 0,
            notch: notch(&screen, area),
        }
    };
    NSScreen::screens(marker).iter().enumerate().map(read).collect()
}

#[must_use]
pub fn cursor() -> Option<Point> {
    match MainThreadMarker::new() {
        Some(marker) => Some(point_from_system(NSEvent::mouseLocation(), ground(marker))),
        None => quartz_cursor(),
    }
}

#[must_use]
pub fn shift_down() -> bool {
    if MainThreadMarker::new().is_some() {
        NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift)
    } else {
        (unsafe { CGEventSourceFlagsState(COMBINED_SESSION) }) & SHIFT_MASK != 0
    }
}

#[must_use]
pub fn left_button_down() -> bool {
    if MainThreadMarker::new().is_some() {
        NSEvent::pressedMouseButtons() & 1 != 0
    } else {
        unsafe { CGEventSourceButtonState(COMBINED_SESSION, LEFT_MOUSE_BUTTON) }
    }
}

#[must_use]
pub fn front_spot() -> Option<Spot> {
    super::fullscreen::front_window().map(Spot::Over)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn pointer_and_modifiers_can_be_read_off_the_main_thread() {
        let asked = std::thread::spawn(|| {
            let _ = shift_down();
            let _ = left_button_down();
            cursor()
        });
        assert!(asked.join().ok().flatten().is_some());
    }
}
