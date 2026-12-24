use std::ptr::NonNull;

use objc2::{MainThreadMarker, available};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSScreen};
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_foundation::{NSPoint, NSRect};

use crate::screen::{Pixels, Point, Screen, Spot};

#[link(name = "ColorSync", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> Option<NonNull<CFUUID>>;
}

fn whole(value: f64) -> i32 {
    value.round() as i32
}

pub(super) fn ground(marker: MainThreadMarker) -> f64 {
    NSScreen::screens(marker).firstObject().map_or(0.0, |screen| screen.frame().size.height)
}

pub(super) fn from_system(rect: NSRect, ground: f64) -> Pixels {
    Pixels::new(whole(rect.origin.x), whole(ground - rect.origin.y - rect.size.height), whole(rect.size.width), whole(rect.size.height))
}

pub(super) fn point_from_system(at: NSPoint, ground: f64) -> Point {
    Point { x: at.x.floor() as i32, y: (ground - at.y).floor() as i32 }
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
    let deep = screen.safeAreaInsets().top;
    if deep <= 0.0 || left.size.width <= 0.0 || right.size.width <= 0.0 {
        return None;
    }
    let from = left.origin.x + left.size.width;
    let wide = right.origin.x - from;
    (wide > 0.0).then(|| Pixels::new(whole(from), area.top, whole(wide), whole(deep)))
}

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
    MainThreadMarker::new().map(|marker| point_from_system(NSEvent::mouseLocation(), ground(marker)))
}

#[must_use]
pub fn shift_down() -> bool {
    NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift)
}

#[must_use]
pub fn left_button_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}

#[must_use]
pub fn front_spot() -> Option<Spot> {
    let marker = MainThreadMarker::new()?;
    NSScreen::mainScreen(marker).map(|screen| Spot::Over(from_system(screen.frame(), ground(marker))))
}
