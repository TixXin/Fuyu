use std::{collections::HashMap, ptr::NonNull};

use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};

use super::{
    front::{process as front_process, program},
    screens::screens,
    space,
};
use crate::{
    desktop::{Desk, Seen, hides},
    rules::{
        fullscreen::{
            Fullscreen,
            mac::{Display, Shown, covered_all, front_of, front_window as pick_front_window, is_full_space, is_listed, nearest},
        },
        mac::bundle_stem,
    },
    screen::{Pixels, Screen},
};

const ON_SCREEN_ONLY: u32 = 1;
const JUST_THIS_ONE: u32 = 1 << 3;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;

type Facts = CFDictionary<CFString, CFType>;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Option<NonNull<CFArray<Facts>>>;
}

fn number(facts: &Facts, key: &str) -> Option<f64> {
    facts.get(&CFString::from_str(key))?.downcast_ref::<CFNumber>()?.as_f64()
}

fn text(facts: &Facts, key: &str) -> Option<String> {
    Some(facts.get(&CFString::from_str(key))?.downcast_ref::<CFString>()?.to_string())
}

fn area(facts: &Facts) -> Option<Pixels> {
    let bounds = facts.get(&CFString::from_str("kCGWindowBounds"))?.downcast::<CFDictionary>().ok()?;
    let bounds: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(bounds) };
    let side = |key| number(&bounds, key).map(|value| value.round() as i32);
    Some(Pixels::new(side("X")?, side("Y")?, side("Width")?, side("Height")?))
}

pub(super) fn one_window(id: u32) -> Option<Pixels> {
    let list = unsafe { CFRetained::from_raw(CGWindowListCopyWindowInfo(JUST_THIS_ONE, id)?) };
    let facts = list.iter().next()?;
    let shown = facts.get(&CFString::from_str("kCGWindowIsOnscreen"))?.downcast_ref::<CFBoolean>()?.as_bool();
    if shown { area(&facts) } else { None }
}

fn windows(never: &[String]) -> Vec<Shown> {
    let Some(list) = (unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | WITHOUT_THE_DESKTOP, 0) }) else { return Vec::new() };
    let list = unsafe { CFRetained::from_raw(list) };
    let own = f64::from(std::process::id());
    let mut listed_by_pid: HashMap<i64, bool> = HashMap::new();
    let mut read = |facts: CFRetained<Facts>| {
        let process = number(&facts, "kCGWindowOwnerPID")?;
        if number(&facts, "kCGWindowLayer")? != 0.0 || process == own {
            return None;
        }
        let pid = process as i64;
        let listed = if never.is_empty() {
            false
        } else {
            *listed_by_pid.entry(pid).or_insert_with(|| {
                let owner = text(&facts, "kCGWindowOwnerName").unwrap_or_default();
                let path = i32::try_from(pid).ok().and_then(program).unwrap_or_default();
                let stem = bundle_stem(&path).unwrap_or_default();
                is_listed(never, &[path.as_str(), stem, owner.as_str()])
            })
        };
        Some(Shown { process: pid, area: area(&facts)?, clear: number(&facts, "kCGWindowAlpha").is_some_and(|alpha| alpha <= 0.0), listed })
    };
    list.iter().filter_map(&mut read).collect()
}

fn displays(screens: &[Screen]) -> Vec<Display> {
    let spaces = space::full_displays();
    screens
        .iter()
        .map(|screen| {
            let managed = space::display_name(screen.area);
            Display { area: screen.area, full_space: is_full_space(&spaces, &screen.id, managed.as_deref(), screen.primary) }
        })
        .collect()
}

pub(super) fn front(island: Pixels, process: i64) -> (bool, bool) {
    let screens = screens();
    let displays = screens.iter().map(|screen| Display { area: screen.area, full_space: false }).collect::<Vec<_>>();
    let works = screens.iter().map(|screen| screen.work).collect::<Vec<_>>();
    let home = nearest(island, &displays);
    front_of(process, &windows(&[]), &displays, &works).map_or((true, false), |(at, filled)| (Some(at) == home, filled))
}

pub(super) fn front_window() -> Option<Pixels> {
    let pid = front_process()?;
    if u32::try_from(pid).is_ok_and(|pid| pid == std::process::id()) {
        return None;
    }
    let own = windows(&[]).into_iter().filter(|window| window.process == i64::from(pid)).collect::<Vec<_>>();
    let displays = screens().iter().map(|screen| Display { area: screen.area, full_space: false }).collect::<Vec<_>>();
    pick_front_window(&own, &displays)
}

#[must_use]
pub fn desks() -> Vec<Desk> {
    let screens = screens();
    let displays = displays(&screens);
    let windows = windows(&[]);
    let full = covered_all(&windows, &displays);
    let seen = |at: usize, screen: &Screen| {
        if full.contains(&at) {
            Seen::Fullscreen
        } else if windows.iter().any(|window| !window.clear && hides(&window.area, &screen.work)) {
            Seen::Covered
        } else {
            Seen::Open
        }
    };
    screens.into_iter().enumerate().map(|(at, screen)| Desk { seen: seen(at, &screen), screen }).collect()
}

#[must_use]
pub fn covered() -> Vec<Pixels> {
    let displays = displays(&screens());
    let taken = covered_all(&windows(&[]), &displays);
    taken.into_iter().map(|at| displays[at].area).collect()
}

pub(super) fn look(island: Pixels, never: &[String], before: Fullscreen) -> Fullscreen {
    let displays = displays(&screens());
    if displays.is_empty() {
        return before;
    }
    let taken = covered_all(&windows(never), &displays);
    let home = nearest(island, &displays);
    Fullscreen { somewhere: !taken.is_empty(), here: home.is_some_and(|at| taken.contains(&at)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn visible_windows_and_covered_displays_are_read_without_ours() {
        let own = i64::from(std::process::id());
        assert!(windows(&[]).iter().all(|window| window.process != own));
        let _ = covered();
    }
}
