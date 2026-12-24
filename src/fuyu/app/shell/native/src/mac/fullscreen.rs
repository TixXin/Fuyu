use std::ptr::NonNull;

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};

use super::{screens::screens, space};
use crate::{
    rules::fullscreen::{
        Fullscreen,
        mac::{Display, Shown, covered as taken, front_of, nearest},
    },
    screen::Pixels,
};

const ON_SCREEN_ONLY: u32 = 1;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;

type Facts = CFDictionary<CFString, CFType>;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Option<NonNull<CFArray<Facts>>>;
}

fn number(facts: &Facts, key: &str) -> Option<f64> {
    facts.get(&CFString::from_str(key))?.downcast_ref::<CFNumber>()?.as_f64()
}

fn area(facts: &Facts) -> Option<Pixels> {
    let bounds = facts.get(&CFString::from_str("kCGWindowBounds"))?.downcast::<CFDictionary>().ok()?;
    let bounds: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(bounds) };
    let side = |key| number(&bounds, key).map(|value| value.round() as i32);
    Some(Pixels::new(side("X")?, side("Y")?, side("Width")?, side("Height")?))
}

fn windows() -> Vec<Shown> {
    let Some(list) = (unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | WITHOUT_THE_DESKTOP, 0) }) else { return Vec::new() };
    let list = unsafe { CFRetained::from_raw(list) };
    let own = f64::from(std::process::id());
    let read = |facts: CFRetained<Facts>| {
        let process = number(&facts, "kCGWindowOwnerPID")?;
        if number(&facts, "kCGWindowLayer")? != 0.0 || process == own {
            return None;
        }
        Some(Shown { process: process as i64, area: area(&facts)?, clear: number(&facts, "kCGWindowAlpha").is_some_and(|alpha| alpha <= 0.0) })
    };
    list.iter().filter_map(read).collect()
}

pub(super) fn front(island: Pixels, process: i64) -> (bool, bool) {
    let screens = screens();
    let displays = screens.iter().map(|screen| Display { area: screen.area, full_space: false }).collect::<Vec<_>>();
    let works = screens.iter().map(|screen| screen.work).collect::<Vec<_>>();
    let home = nearest(island, &displays);
    front_of(process, &windows(), &displays, &works).map_or((true, false), |(at, filled)| (Some(at) == home, filled))
}

fn displays() -> Vec<Display> {
    let spaces = space::full_displays();
    let is_full = |id: &str| match spaces.as_slice() {
        [(_, only)] => *only,
        several => several.iter().any(|(name, full)| *full && name == id),
    };
    screens().iter().map(|screen| Display { area: screen.area, full_space: is_full(&screen.id) }).collect()
}

#[must_use]
pub fn covered() -> Vec<Pixels> {
    let displays = displays();
    let taken = taken(&windows(), &displays);
    displays.iter().enumerate().filter(|(at, display)| display.full_space || taken == Some(*at)).map(|(_, display)| display.area).collect()
}

pub(super) fn look(island: Pixels, before: Fullscreen) -> Fullscreen {
    let displays = displays();
    if displays.is_empty() {
        return before;
    }
    let taken = taken(&windows(), &displays);
    Fullscreen { somewhere: taken.is_some(), here: taken.is_some() && taken == nearest(island, &displays) }
}
