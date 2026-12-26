use std::time::Duration;

use app_shell_native::{Pixels, Point, Screen, Spot, nearest};
use fuyu_system_capture::pin_window::{
    FOLDED_SIDE, MAX_SCREEN_SHARE, MAX_ZOOM, MIN_OPACITY, MIN_ZOOM, ZOOM_STEP,
};

const SMALLEST: i32 = 16;
const LARGEST: f32 = 32_000.0;
const REACHABLE: f32 = 40.0;
const SLOP: f32 = 6.0;
const TWICE_MS: f64 = 350.0;
const SNAP: f32 = 0.02;
const FADE: f32 = 0.1;

pub fn whole(value: f32) -> i32 {
    value.round() as i32
}

pub fn zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

pub fn opacity(opacity: f32) -> f32 {
    if opacity.is_finite() {
        opacity.clamp(MIN_OPACITY, 1.0)
    } else {
        1.0
    }
}

pub fn next_zoom(from: f32, closer: bool) -> f32 {
    let next = zoom(if closer {
        from * ZOOM_STEP
    } else {
        from / ZOOM_STEP
    });
    if (next - 1.0).abs() < SNAP { 1.0 } else { next }
}

pub fn next_opacity(from: f32, more: bool) -> f32 {
    let next = if more { from + FADE } else { from - FADE };
    (next.clamp(MIN_OPACITY, 1.0) * 10.0).round() / 10.0
}

pub fn sized(natural: (u32, u32), zoom: f32, backing: f32) -> (i32, i32) {
    let side =
        |pixels: u32| whole((pixels as f32 * zoom / backing.max(0.1)).min(LARGEST)).max(SMALLEST);
    (side(natural.0), side(natural.1))
}

pub fn most_zoom(screen: &Screen, natural: (u32, u32), backing: f32) -> f32 {
    let side = |room: i32, pixels: u32| {
        (room as f32 * MAX_SCREEN_SHARE).floor() * backing.max(0.1) / pixels.max(1) as f32
    };
    side(screen.area.width(), natural.0).min(side(screen.area.height(), natural.1))
}

pub fn folded(open: (i32, i32), unit: f32) -> (i32, i32) {
    let side = whole(FOLDED_SIDE as f32 * unit)
        .min(open.0)
        .min(open.1)
        .max(1);
    (side, side)
}

pub fn placed(at: Point, size: (i32, i32)) -> Pixels {
    Pixels::new(at.x, at.y, size.0, size.1)
}

pub fn zoomed(shown: Pixels, about: Point, size: (i32, i32)) -> Point {
    let part = |at: i32, from: i32, length: i32| {
        if length > 0 {
            ((at - from) as f32 / length as f32).clamp(0.0, 1.0)
        } else {
            0.5
        }
    };
    let (across, down) = (
        part(about.x, shown.left, shown.width()),
        part(about.y, shown.top, shown.height()),
    );
    let held = (
        shown.left as f32 + shown.width() as f32 * across,
        shown.top as f32 + shown.height() as f32 * down,
    );
    Point {
        x: whole(held.0 - size.0 as f32 * across),
        y: whole(held.1 - size.1 as f32 * down),
    }
}

pub fn centred(shown: Pixels, size: (i32, i32)) -> Point {
    Point {
        x: shown.left - (size.0 - shown.width()).div_euclid(2),
        y: shown.top - (size.1 - shown.height()).div_euclid(2),
    }
}

fn inside(at: i32, length: i32, from: i32, to: i32) -> i32 {
    at.min(to - length).max(from)
}

fn clamped(at: Point, size: (i32, i32), area: Pixels) -> Point {
    Point {
        x: inside(at.x, size.0, area.left, area.right),
        y: inside(at.y, size.1, area.top, area.bottom),
    }
}

pub fn reached(shown: Pixels, screens: &[Screen]) -> Point {
    let stays = Point {
        x: shown.left,
        y: shown.top,
    };
    let seen = screens.iter().any(|screen| {
        let least = whole(REACHABLE * screen.scale);
        shown.overlap(&screen.area).is_some_and(|part| {
            part.width() >= shown.width().min(least) && part.height() >= shown.height().min(least)
        })
    });
    match nearest(screens, Spot::Over(shown)) {
        Some(screen) if !seen => clamped(stays, (shown.width(), shown.height()), screen.work),
        _ => stays,
    }
}

pub fn by_pointer(pointer: Option<Point>, size: (i32, i32), screens: &[Screen]) -> Point {
    let chosen = pointer
        .and_then(|at| nearest(screens, Spot::At(at)))
        .or_else(|| screens.iter().find(|screen| screen.primary))
        .or_else(|| screens.first());
    let Some(screen) = chosen else {
        return pointer.unwrap_or_default();
    };
    let at = pointer.unwrap_or(Point {
        x: screen.work.left + (screen.work.width() - size.0) / 2,
        y: screen.work.top + (screen.work.height() - size.1) / 2,
    });
    clamped(at, size, screen.work)
}

pub fn is_twice(before: (Duration, Point), now: (Duration, Point), unit: f32) -> bool {
    let (across, down) = ((now.1.x - before.1.x) as f32, (now.1.y - before.1.y) as f32);
    now.0.saturating_sub(before.0).as_secs_f64() * 1000.0 <= TWICE_MS
        && across.hypot(down) <= SLOP * unit
}

pub fn outset(area: Pixels, by: i32) -> Pixels {
    Pixels {
        left: area.left - by,
        top: area.top - by,
        right: area.right + by,
        bottom: area.bottom + by,
    }
}

pub fn union(one: Pixels, other: Pixels) -> Pixels {
    Pixels {
        left: one.left.min(other.left),
        top: one.top.min(other.top),
        right: one.right.max(other.right),
        bottom: one.bottom.max(other.bottom),
    }
}

fn work_at(at: Point, screens: &[Screen]) -> Option<Pixels> {
    nearest(screens, Spot::At(at)).map(|screen| screen.work)
}

pub fn menu_room(at: Point, size: (i32, i32), screens: &[Screen]) -> Pixels {
    let work = work_at(at, screens);
    let left = if work.is_some_and(|work| at.x + size.0 > work.right && at.x - size.0 >= work.left)
    {
        at.x - size.0
    } else {
        at.x
    };
    let top = if work.is_some_and(|work| at.y + size.1 > work.bottom && at.y - size.1 >= work.top) {
        at.y - size.1
    } else {
        at.y
    };
    Pixels::new(left, top, size.0, size.1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around {
    pub window: Pixels,
    pub above: bool,
    pub leftward: bool,
}

pub fn around(shown: Pixels, bar: (i32, i32), margin: i32, screens: &[Screen]) -> Around {
    let work = work_at(
        Point {
            x: shown.left,
            y: shown.top,
        },
        screens,
    );
    let wide = shown.width().max(bar.0);
    let above = work.is_some_and(|work| {
        shown.bottom + bar.1 + margin > work.bottom && shown.top - bar.1 - margin >= work.top
    });
    let leftward = work.is_some_and(|work| {
        shown.left + wide + margin > work.right && shown.right - wide - margin >= work.left
    });
    let left = if leftward {
        shown.right - wide
    } else {
        shown.left
    };
    let top = if above { shown.top - bar.1 } else { shown.top };
    Around {
        window: outset(Pixels::new(left, top, wide, shown.height() + bar.1), margin),
        above,
        leftward,
    }
}

pub fn decoded(natural: (u32, u32), zoom: f32, side: Option<f32>) -> (u32, u32) {
    let factor = match side {
        Some(side) => (side / natural.0.max(1) as f32).max(side / natural.1.max(1) as f32),
        None => zoom,
    }
    .min(1.0);
    let part = |pixels: u32| ((pixels as f32 * factor).ceil() as u32).clamp(1, pixels.max(1));
    (part(natural.0), part(natural.1))
}

#[cfg(test)]
mod tests;
