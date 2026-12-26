use std::{ffi::c_void, thread};

use super::{SETTLE, delta};
use crate::selection::mac::may_post_events;

const NOTCH: i32 = 120;
const NOTCH_IN_POINTS: i32 = 80;
const PIXELS: u32 = 0;
const SESSION_TAP: u32 = 1;
const AS_LEFT: f64 = 1.5;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *const c_void;
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        units: u32,
        wheels: u32,
        down: i32,
        across: i32,
        deep: i32,
    ) -> *const c_void;
    fn CGEventGetLocation(event: *const c_void) -> Spot;
    fn CGEventSetLocation(event: *const c_void, at: Spot);
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CGWarpMouseCursorPosition(at: Spot) -> i32;
    fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const c_void);
}

struct Event(*const c_void);

impl Event {
    fn owned(event: *const c_void) -> Option<Self> {
        (!event.is_null()).then_some(Self(event))
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn turned(at: Spot, amount: i32, sideways: bool) -> Option<Event> {
    let points = delta(amount, false).saturating_mul(NOTCH_IN_POINTS) / NOTCH;
    let (down, across) = if sideways { (0, points) } else { (points, 0) };
    let event = unsafe { CGEventCreateScrollWheelEvent2(std::ptr::null(), PIXELS, 2, down, across, 0) };
    let event = Event::owned(event)?;
    unsafe { CGEventSetLocation(event.0, at) };
    Some(event)
}

fn pointer() -> Option<Spot> {
    let event = Event::owned(unsafe { CGEventCreate(std::ptr::null()) })?;
    Some(unsafe { CGEventGetLocation(event.0) })
}

fn point_at(at: Spot) {
    unsafe {
        CGWarpMouseCursorPosition(at);
        CGAssociateMouseAndMouseCursorPosition(1);
    }
}

fn is_as_left(now: Spot, left: Spot) -> bool {
    (now.x - left.x).abs() <= AS_LEFT && (now.y - left.y).abs() <= AS_LEFT
}

pub fn scroll(at: (i32, i32), amount: i32, sideways: bool) -> bool {
    if !may_post_events() {
        return false;
    }
    let at = Spot { x: f64::from(at.0), y: f64::from(at.1) };
    let Some(event) = turned(at, amount, sideways) else {
        return true;
    };
    let before = pointer();
    point_at(at);
    unsafe { CGEventPost(SESSION_TAP, event.0) };
    thread::sleep(SETTLE);
    if let Some(before) = before
        && pointer().is_some_and(|now| is_as_left(now, at))
    {
        point_at(before);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTINUOUS: u32 = 88;
    const POINTS_DOWN: u32 = 96;
    const POINTS_ACROSS: u32 = 97;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGEventGetIntegerValueField(event: *const c_void, field: u32) -> i64;
    }

    fn told(amount: i32, sideways: bool) -> [i64; 3] {
        let at = Spot { x: -40.0, y: 300.0 };
        let event = turned(at, amount, sideways).unwrap();
        assert_eq!(unsafe { CGEventGetLocation(event.0) }, at);
        [CONTINUOUS, POINTS_DOWN, POINTS_ACROSS]
            .map(|field| unsafe { CGEventGetIntegerValueField(event.0, field) })
    }

    #[test]
    fn further_along_is_a_smooth_step_down_or_to_the_right() {
        assert_eq!(told(360, false), [1, -240, 0]);
        assert_eq!(told(360, true), [1, 0, -240]);
        assert_eq!(told(-180, false), [1, 120, 0]);
    }

    #[test]
    fn the_pointer_only_goes_back_when_the_user_has_not_moved_it() {
        let at = Spot { x: 100.0, y: 100.0 };
        assert!(is_as_left(Spot { x: 100.9, y: 99.2 }, at));
        assert!(!is_as_left(Spot { x: 103.0, y: 100.0 }, at));
    }
}
