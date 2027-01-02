use crate::screen::Pixels;

const SLACK: i32 = 1;
const SMALLEST: i32 = 2;
const STRIP: i32 = 160;
const STRIP_SHARE: i32 = 4;
const GAP: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) process: i64,
    pub(crate) area: Pixels,
    pub(crate) clear: bool,
    pub(crate) listed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Display {
    pub(crate) area: Pixels,
    pub(crate) full_space: bool,
}

fn near(one: i32, other: i32) -> bool {
    one.abs_diff(other) <= SLACK.unsigned_abs()
}

fn same(one: Pixels, other: Pixels) -> bool {
    near(one.left, other.left) && near(one.top, other.top) && near(one.width(), other.width()) && near(one.height(), other.height())
}

fn is_strip(area: Pixels, display: Pixels) -> bool {
    area.height() <= STRIP && area.height() < display.height() / STRIP_SHARE
}

fn sits_above(strip: Pixels, display: Pixels) -> bool {
    strip.height() <= STRIP && near(strip.bottom, display.top) && strip.left < display.right && strip.right > display.left
}

fn bare_name(name: &str) -> String {
    let last = name.trim().trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().trim();
    let lower = last.to_lowercase();
    lower
        .strip_suffix(".app")
        .or_else(|| lower.strip_suffix(".exe"))
        .map_or(lower.clone(), str::to_owned)
}

pub(crate) fn is_listed(never: &[String], candidates: &[&str]) -> bool {
    if never.is_empty() {
        return false;
    }
    candidates.iter().any(|candidate| {
        let plain = bare_name(candidate);
        !plain.is_empty() && never.iter().any(|entry| bare_name(entry) == plain)
    })
}

pub(crate) fn is_full_space(spaces: &[(String, bool)], id: &str, managed: Option<&str>, primary: bool) -> bool {
    let find = |wanted: &str| spaces.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, full)| *full);
    if let Some(found) = managed.and_then(find).or_else(|| find(id)) {
        return found;
    }
    match spaces {
        [(_, only)] => *only,
        _ if primary => find("Main").unwrap_or(false),
        _ => false,
    }
}

pub(crate) fn owner(area: Pixels, displays: &[Display]) -> Option<usize> {
    displays
        .iter()
        .enumerate()
        .filter(|(_, display)| display.area.shared_area(&area) > 0)
        .max_by_key(|(at, display)| (display.area.shared_area(&area), usize::MAX - at))
        .map(|(at, _)| at)
}

pub(crate) fn nearest(area: Pixels, displays: &[Display]) -> Option<usize> {
    let middle = area.middle();
    let mut home = None;
    let mut largest = 0;
    let mut closest = u128::MAX;
    for (at, display) in displays.iter().enumerate() {
        let shared = display.area.shared_area(&area);
        if shared > 0 && shared >= largest {
            largest = shared;
            home = Some(at);
        } else if largest == 0 {
            let distance = display.area.distance(middle);
            if distance < closest {
                closest = distance;
                home = Some(at);
            }
        }
    }
    home
}

fn placed<'a>(windows: &'a [Shown], displays: &[Display]) -> Vec<(&'a Shown, usize)> {
    let seen = windows.iter().filter(|window| !window.clear && window.area.width() >= SMALLEST && window.area.height() >= SMALLEST);
    seen.filter_map(|window| Some((window, owner(window.area, displays)?))).collect()
}

fn fills(window: Pixels, display: Pixels, work: Pixels) -> bool {
    let bare = window.overlap(&display) == Some(display) && work.overlap(&display) != Some(display);
    let reaches = window.left <= work.left + GAP && window.top <= work.top + GAP && window.right >= work.right - GAP && window.bottom >= work.bottom - GAP;
    let stays = window.left >= display.left - GAP && window.top >= display.top - GAP && window.right <= display.right + GAP && window.bottom <= display.bottom + GAP;
    !bare && !work.is_empty() && reaches && stays
}

fn belongs(strip: Pixels, body: Pixels, display: Pixels, work: Pixels) -> bool {
    let near = |one: i32, other: i32| one.abs_diff(other) <= GAP.unsigned_abs();
    let edges = [(strip.top, display.top), (strip.bottom, display.top), (strip.top, work.top), (strip.top, body.top), (strip.bottom, body.top)];
    strip.left < body.right && strip.right > body.left && edges.iter().any(|(one, other)| near(*one, *other))
}

fn pick_front<'a>(placed: &[(&'a Shown, usize)], displays: &[Display]) -> Option<(&'a Shown, usize)> {
    let &(first, on) = placed.first()?;
    let is_body = |&&(window, at): &&(&Shown, usize)| {
        window.process == first.process && !is_strip(window.area, displays[at].area) && (at == on || sits_above(first.area, displays[at].area))
    };
    let body = is_strip(first.area, displays[on].area).then(|| placed.iter().skip(1).find(is_body)).flatten();
    Some(body.copied().unwrap_or((first, on)))
}

pub(crate) fn front_window(windows: &[Shown], displays: &[Display]) -> Option<Pixels> {
    if displays.is_empty() {
        return windows
            .iter()
            .find(|window| !window.clear && window.area.width() >= SMALLEST && window.area.height() >= SMALLEST)
            .map(|window| window.area);
    }
    pick_front(&placed(windows, displays), displays).map(|(window, _)| window.area)
}

pub(crate) fn front_of(process: i64, windows: &[Shown], displays: &[Display], works: &[Pixels]) -> Option<(usize, bool)> {
    let own = windows.iter().filter(|window| window.process == process).copied().collect::<Vec<_>>();
    let placed = placed(&own, displays);
    let &(first, on) = placed.first()?;
    let is_body = |&&(window, at): &&(&Shown, usize)| {
        let attached = if at == on { belongs(first.area, window.area, displays[on].area, works[on]) } else { sits_above(first.area, displays[at].area) };
        !is_strip(window.area, displays[at].area) && attached
    };
    let body = is_strip(first.area, displays[on].area).then(|| placed.iter().skip(1).find(is_body)).flatten();
    let (window, at) = body.copied().unwrap_or((first, on));
    Some((at, fills(window.area, displays[at].area, works[at])))
}

pub(crate) fn covered(windows: &[Shown], displays: &[Display]) -> Option<usize> {
    let (window, at) = pick_front(&placed(windows, displays), displays)?;
    (!window.listed && (displays[at].full_space || same(window.area, displays[at].area))).then_some(at)
}

pub(crate) fn covered_all(windows: &[Shown], displays: &[Display]) -> Vec<usize> {
    let front_taken = covered(windows, displays);
    let placed = placed(windows, displays);
    (0..displays.len())
        .filter(|&at| {
            if front_taken == Some(at) {
                return true;
            }
            let on_display = placed.iter().filter(|&&(_, owner)| owner == at).copied().collect::<Vec<_>>();
            pick_front(&on_display, displays)
                .is_some_and(|(window, _)| !window.listed && (displays[at].full_space || same(window.area, displays[at].area)))
        })
        .collect()
}

#[cfg(test)]
mod tests;
