use crate::screen::Pixels;

const SLACK: i32 = 1;
const SMALLEST: i32 = 2;
const STRIP: i32 = 160;
const STRIP_SHARE: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) process: i64,
    pub(crate) area: Pixels,
    pub(crate) clear: bool,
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

pub(crate) fn owner(area: Pixels, displays: &[Display]) -> Option<usize> {
    displays.iter().enumerate().filter(|(_, display)| display.area.shared_area(&area) > 0).max_by_key(|(at, display)| (display.area.shared_area(&area), usize::MAX - at)).map(|(at, _)| at)
}

pub(crate) fn nearest(area: Pixels, displays: &[Display]) -> Option<usize> {
    owner(area, displays).or_else(|| (0..displays.len()).min_by_key(|at| displays[*at].area.distance(area.middle())))
}

pub(crate) fn covered(windows: &[Shown], displays: &[Display]) -> Option<usize> {
    let placed = windows
        .iter()
        .filter(|window| !window.clear && window.area.width() >= SMALLEST && window.area.height() >= SMALLEST)
        .filter_map(|window| Some((window, owner(window.area, displays)?)))
        .collect::<Vec<_>>();
    let &(first, on) = placed.first()?;
    let is_body = |&&(window, at): &&(&Shown, usize)| {
        window.process == first.process && !is_strip(window.area, displays[at].area) && (at == on || sits_above(first.area, displays[at].area))
    };
    let body = is_strip(first.area, displays[on].area).then(|| placed.iter().skip(1).find(is_body)).flatten();
    let (window, at) = body.copied().unwrap_or((first, on));
    (displays[at].full_space || same(window.area, displays[at].area)).then_some(at)
}

#[cfg(test)]
mod tests;
