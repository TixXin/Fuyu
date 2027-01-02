use std::{ffi::c_void, ptr::NonNull};

use objc2::{MainThreadMarker, available, msg_send};
use objc2_app_kit::{NSEvent, NSScreen};
use objc2_core_foundation::{CFRetained, CFUUID, CGPoint, CGRect};
use objc2_foundation::{NSPoint, NSRect, ns_string};

use crate::{
    rules::mac::{from_cocoa_point, from_cocoa_rect, from_quartz_point, from_quartz_rect, notch_from_areas},
    screen::{Pixels, Point, Screen, Spot},
};

const COMBINED_SESSION: i32 = 0;
const LEFT_MOUSE_BUTTON: u32 = 0;
const SHIFT_MASK: u64 = 0x0002_0000;
const MAX_DISPLAYS: usize = 16;

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> Option<NonNull<CFUUID>>;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayCopyDisplayMode(display: u32) -> *const c_void;
    fn CGDisplayMirrorsDisplay(display: u32) -> u32;
    fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeGetWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeRelease(mode: *const c_void);
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
    fn CGGetActiveDisplayList(max_displays: u32, active_displays: *mut u32, display_count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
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

fn display(screen: &NSScreen) -> u32 {
    let number = screen.deviceDescription().objectForKey(ns_string!("NSScreenNumber"));
    number.map_or(0, |number| unsafe { msg_send![&*number, unsignedIntValue] })
}

fn notch(screen: &NSScreen, area: Pixels) -> Option<Pixels> {
    if !available!(macos = 12.0) {
        return None;
    }
    let (left, right) = (screen.auxiliaryTopLeftArea(), screen.auxiliaryTopRightArea());
    let aux_height = left.size.height.min(right.size.height);
    notch_from_areas(area.top, screen.safeAreaInsets().top, left.origin.x, left.size.width, right.origin.x, right.size.width, aux_height)
}

fn unmirrored(ids: &[u32], mirrors: impl Fn(u32) -> u32) -> Vec<u32> {
    ids.iter().copied().filter(|&id| mirrors(id) == 0).collect()
}

fn clean_backing(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 { scale } else { 1.0 }
}

fn cg_backing_scale(display: u32) -> f64 {
    let mode = unsafe { CGDisplayCopyDisplayMode(display) };
    if mode.is_null() {
        return 1.0;
    }
    let (pixels, points) = unsafe { (CGDisplayModeGetPixelWidth(mode), CGDisplayModeGetWidth(mode)) };
    unsafe { CGDisplayModeRelease(mode) };
    if pixels > 0 && points > 0 {
        clean_backing(pixels as f64 / points as f64)
    } else {
        1.0
    }
}

fn cg_screens_with_backing() -> Vec<(Screen, f64)> {
    let mut ids = [0u32; MAX_DISPLAYS];
    let mut count = 0u32;
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) } != 0 {
        return Vec::new();
    }
    let main = unsafe { CGMainDisplayID() };
    let shown = (count as usize).min(ids.len());
    unmirrored(&ids[..shown], |id| unsafe { CGDisplayMirrorsDisplay(id) })
        .into_iter()
        .map(|id| {
            let rect = unsafe { CGDisplayBounds(id) };
            let area = from_quartz_rect(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height);
            let screen = Screen { id: name(id), area, work: area, scale: 1.0, primary: id == main, notch: None };
            (screen, cg_backing_scale(id))
        })
        .collect()
}

#[must_use]
pub fn screens() -> Vec<Screen> {
    screens_with_backing().into_iter().map(|(screen, _)| screen).collect()
}

#[must_use]
pub fn screens_with_backing() -> Vec<(Screen, f64)> {
    let Some(marker) = MainThreadMarker::new() else { return cg_screens_with_backing() };
    screens_and_backing_with_ground(marker).0
}

pub(super) fn screens_with_ground(marker: MainThreadMarker) -> (Vec<Screen>, f64) {
    let (screens, ground) = screens_and_backing_with_ground(marker);
    (screens.into_iter().map(|(screen, _)| screen).collect(), ground)
}

fn screens_and_backing_with_ground(marker: MainThreadMarker) -> (Vec<(Screen, f64)>, f64) {
    let screens = NSScreen::screens(marker);
    let Some(main) = screens.firstObject() else { return (Vec::new(), 0.0) };
    let ground = main.frame().size.height;
    let read = |(at, screen): (usize, objc2::rc::Retained<NSScreen>)| {
        let area = from_system(screen.frame(), ground);
        let built = Screen {
            id: name(display(&screen)),
            area,
            work: from_system(screen.visibleFrame(), ground),
            scale: 1.0,
            primary: at == 0,
            notch: notch(&screen, area),
        };
        (built, clean_backing(screen.backingScaleFactor()))
    };
    (screens.iter().enumerate().map(read).collect(), ground)
}

#[must_use]
pub fn cursor() -> Option<Point> {
    match MainThreadMarker::new() {
        Some(marker) => {
            let ground = ground(marker);
            if ground > 0.0 { Some(point_from_system(NSEvent::mouseLocation(), ground)) } else { quartz_cursor() }
        }
        None => quartz_cursor(),
    }
}

#[must_use]
pub fn shift_down() -> bool {
    (unsafe { CGEventSourceFlagsState(COMBINED_SESSION) }) & SHIFT_MASK != 0
}

#[must_use]
pub fn left_button_down() -> bool {
    unsafe { CGEventSourceButtonState(COMBINED_SESSION, LEFT_MOUSE_BUTTON) }
}

#[must_use]
pub fn front_spot() -> Option<Spot> {
    super::fullscreen::front_window().map(Spot::Over)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_secondary_displays_are_filtered_out() {
        assert_eq!(unmirrored(&[1, 2, 3], |id| if id == 2 { 1 } else { 0 }), [1, 3]);
        assert_eq!(unmirrored(&[], |_| 0), Vec::<u32>::new());
    }

    #[test]
    fn invalid_backing_scales_fall_back_to_one() {
        assert_eq!(clean_backing(2.0), 2.0);
        assert_eq!(clean_backing(1.0), 1.0);
        assert_eq!(clean_backing(0.0), 1.0);
        assert_eq!(clean_backing(-2.0), 1.0);
        assert_eq!(clean_backing(f64::NAN), 1.0);
        assert_eq!(clean_backing(f64::INFINITY), 1.0);
    }

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn pointer_and_modifiers_can_be_read_off_the_main_thread() {
        let asked = std::thread::spawn(|| {
            let _ = shift_down();
            let _ = left_button_down();
            let _ = screens();
            cursor()
        });
        assert!(asked.join().ok().flatten().is_some());
    }
}
