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
mod tests {
    use super::*;

    fn screen(left: i32, width: i32, height: i32, scale: f32) -> Screen {
        let area = Pixels::new(left, 0, width, height);
        let work = Pixels::new(left, 0, width, height - 40);
        Screen {
            id: left.to_string(),
            area,
            work,
            scale,
            primary: left == 0,
            notch: None,
        }
    }

    fn two() -> [Screen; 2] {
        [screen(0, 1920, 1080, 1.0), screen(1920, 2560, 1440, 1.5)]
    }

    fn after(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn at(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    #[test]
    fn a_notch_of_the_wheel_is_a_tenth_more_or_less_and_stops_at_the_ends() {
        assert!((next_zoom(1.0, true) - 1.1).abs() < 1e-6);
        assert_eq!(next_zoom(next_zoom(1.0, true), false), 1.0);
        assert_eq!(next_zoom(0.91, true), 1.0);
        assert_eq!(next_zoom(7.9, true), 8.0);
        assert_eq!(next_zoom(0.1, false), 0.1);
        assert_eq!(next_opacity(1.0, false), 0.9);
        assert_eq!(next_opacity(0.9, true), 1.0);
        assert_eq!(next_opacity(0.2, false), 0.2);
        assert_eq!(
            (
                zoom(f32::NAN),
                zoom(20.0),
                opacity(f32::INFINITY),
                opacity(-1.0)
            ),
            (1.0, 8.0, 1.0, 0.2)
        );
    }

    #[test]
    fn a_picture_is_shown_in_screen_pixels_and_folds_no_bigger_than_it_is() {
        assert_eq!(sized((400, 200), 0.5, 1.0), (200, 100));
        assert_eq!(sized((400, 200), 1.0, 2.0), (200, 100));
        assert_eq!(sized((100, 100), 0.1, 1.0), (16, 16));
        assert_eq!(folded((200, 100), 1.0), (56, 56));
        assert_eq!(folded((200, 100), 2.0), (100, 100));
        assert_eq!(folded((30, 80), 1.0), (30, 30));
    }

    #[test]
    fn neither_side_takes_more_than_four_fifths_of_the_screen() {
        let [one, _] = two();
        assert_eq!(most_zoom(&one, (384, 100), 1.0), 4.0);
        assert_eq!(most_zoom(&one, (100, 1728), 1.0), 0.5);
        assert_eq!(most_zoom(&one, (3072, 100), 2.0), 1.0);
        let zoom = most_zoom(&one, (30_720, 100), 1.0);
        assert_eq!(sized((30_720, 100), zoom, 1.0), (1536, 16));
    }

    #[test]
    fn zooming_keeps_what_is_under_the_pointer_and_a_new_zoom_keeps_the_centre() {
        let shown = Pixels::new(100, 100, 200, 100);
        assert_eq!(zoomed(shown, at(150, 150), (400, 200)), at(50, 50));
        assert_eq!(zoomed(shown, at(100, 100), (400, 200)), at(100, 100));
        assert_eq!(zoomed(shown, at(9999, 9999), (100, 50)), at(200, 150));
        assert_eq!(centred(shown, (400, 200)), at(0, 50));
    }

    #[test]
    fn a_window_with_less_than_forty_pixels_showing_comes_back_onto_the_nearest_screen() {
        let screens = two();
        let back = |x, y| reached(Pixels::new(x, y, 200, 100), &screens);
        assert_eq!(back(-160, 10), at(-160, 10));
        assert_eq!(back(-161, 10), at(0, 10));
        assert_eq!(back(500, 1041), at(500, 940));
        assert_eq!(back(6000, 3000), at(4280, 1300));
        assert_eq!(
            reached(Pixels::new(4421, 10, 200, 100), &screens),
            at(4280, 10)
        );
        assert_eq!(
            reached(Pixels::new(4420, 10, 200, 100), &screens),
            at(4420, 10)
        );
        assert_eq!(reached(Pixels::new(-10, 10, 20, 20), &screens), at(0, 10));
        assert_eq!(reached(Pixels::new(9000, 10, 20, 20), &[]), at(9000, 10));
    }

    #[test]
    fn a_new_window_appears_by_the_pointer_inside_that_screen() {
        let screens = two();
        assert_eq!(
            by_pointer(Some(at(300, 300)), (200, 100), &screens),
            at(300, 300)
        );
        assert_eq!(
            by_pointer(Some(at(1900, 1070)), (200, 100), &screens),
            at(1720, 940)
        );
        assert_eq!(by_pointer(None, (200, 100), &screens), at(860, 470));
    }

    #[test]
    fn two_presses_close_in_time_and_place_are_a_double_click() {
        let first = (after(1000), at(10, 10));
        assert!(is_twice(first, (after(1350), at(14, 14)), 1.0));
        assert!(!is_twice(first, (after(1351), at(10, 10)), 1.0));
        assert!(!is_twice(first, (after(1100), at(17, 10)), 1.0));
        assert!(is_twice(first, (after(1100), at(19, 10)), 1.5));
    }

    #[test]
    fn room_for_a_menu_or_a_toolbar_goes_the_way_that_has_it() {
        let screens = two();
        assert_eq!(
            menu_room(at(100, 100), (300, 300), &screens),
            Pixels::new(100, 100, 300, 300)
        );
        assert_eq!(
            menu_room(at(1800, 1000), (300, 300), &screens),
            Pixels::new(1500, 700, 300, 300)
        );
        let below = around(Pixels::new(100, 100, 200, 100), (460, 120), 10, &screens);
        assert_eq!(
            (below.window, below.above, below.leftward),
            (Pixels::new(90, 90, 480, 240), false, false)
        );
        let above = around(Pixels::new(1700, 900, 200, 100), (460, 120), 10, &screens);
        assert_eq!(
            (above.window, above.above, above.leftward),
            (Pixels::new(1430, 770, 480, 240), true, true)
        );
    }

    #[test]
    fn only_as_many_pixels_are_decoded_as_are_shown() {
        assert_eq!(decoded((4000, 2000), 0.5, None), (2000, 1000));
        assert_eq!(decoded((4000, 2000), 3.0, None), (4000, 2000));
        assert_eq!(decoded((400, 200), 1.0, Some(56.0)), (112, 56));
        assert_eq!(decoded((40, 20), 1.0, Some(56.0)), (40, 20));
    }
}
