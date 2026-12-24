use serde::{Deserialize, Serialize};

use super::place::scaled;
use crate::place::Rect;

pub const SIDE_GAP: f64 = 8.0;
pub const STANDARD_WIDTH: f64 = 420.0;
pub const MIN_VIEW: (f64, f64) = (320.0, 240.0);
const MEDIUM_WIDTH: f64 = 0.6;
const MEDIUM_HEIGHT: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ViewSize {
    #[default]
    Standard,
    Medium,
    Full,
    Custom {
        width: u32,
        height: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewStep {
    Next,
    ToggleFull,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grip {
    pub north: bool,
    pub south: bool,
    pub east: bool,
    pub west: bool,
}

pub fn step(size: ViewSize, step: ViewStep, before_full: ViewSize) -> ViewSize {
    match (step, size) {
        (ViewStep::Next, ViewSize::Standard | ViewSize::Custom { .. }) => ViewSize::Medium,
        (ViewStep::Next, ViewSize::Medium) => ViewSize::Full,
        (ViewStep::Next, ViewSize::Full) => ViewSize::Standard,
        (ViewStep::ToggleFull, ViewSize::Full) => before_full,
        (ViewStep::ToggleFull, _) => ViewSize::Full,
    }
}

pub fn beside(popup: Rect, (width, height): (i32, i32), area: Rect, gap: i32) -> (Rect, Side) {
    let right = popup.right() + gap;
    let left = popup.left - gap - width;
    let (x, side) = if right + width <= area.right() {
        (right, Side::Right)
    } else if left >= area.left {
        (left, Side::Left)
    } else {
        match roomier(popup, area) {
            Side::Right => ((area.right() - width).max(area.left), Side::Right),
            Side::Left => (area.left, Side::Left),
        }
    };
    let y = popup
        .top
        .clamp(area.top, (area.bottom() - height).max(area.top));
    (Rect::new(x, y, width, height), side)
}

fn roomier(popup: Rect, area: Rect) -> Side {
    if area.right() - popup.right() >= popup.left - area.left {
        Side::Right
    } else {
        Side::Left
    }
}

pub fn view_frame(size: ViewSize, popup: Rect, area: Rect, scale: f64) -> (Rect, Side) {
    let share = |length: i32, part: f64| (f64::from(length) * part).round() as i32;
    let standard = scaled(STANDARD_WIDTH, scale);
    let (width, height) = match size {
        ViewSize::Full => return (area, roomier(popup, area)),
        ViewSize::Standard => (standard, popup.height),
        ViewSize::Medium => (
            share(area.width, MEDIUM_WIDTH).max(standard),
            share(area.height, MEDIUM_HEIGHT).max(popup.height),
        ),
        ViewSize::Custom { width, height } => (
            scaled(f64::from(width), scale),
            scaled(f64::from(height), scale),
        ),
    };
    let fitted = (width.min(area.width).max(1), height.min(area.height).max(1));
    beside(popup, fitted, area, scaled(SIDE_GAP, scale))
}

pub fn resized(start: Rect, grip: Grip, (dx, dy): (i32, i32), scale: f64, area: Rect) -> Rect {
    let least = (scaled(MIN_VIEW.0, scale), scaled(MIN_VIEW.1, scale));
    let (mut left, mut top, mut right, mut bottom) =
        (start.left, start.top, start.right(), start.bottom());
    if grip.west {
        let last = right - least.0;
        left = (left + dx).clamp(area.left.min(last), last);
    }
    if grip.east {
        let first = left + least.0;
        right = (right + dx).clamp(first, area.right().max(first));
    }
    if grip.north {
        let last = bottom - least.1;
        top = (top + dy).clamp(area.top.min(last), last);
    }
    if grip.south {
        let first = top + least.1;
        bottom = (bottom + dy).clamp(first, area.bottom().max(first));
    }
    Rect::new(left, top, right - left, bottom - top)
}
