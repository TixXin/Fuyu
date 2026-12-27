use crate::place::Rect;

pub const POINTER_GAP: f64 = 12.0;

type Point = (i32, i32);
type Size = (i32, i32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Pointer,
    Center,
    At(Point),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub work: Rect,
    pub scale: f64,
    pub pointer: Option<Point>,
    pub flyout: Option<Rect>,
}

pub fn scaled(length: f64, scale: f64) -> i32 {
    (length * scale).round() as i32
}

fn kept(at: i32, length: i32, low: i32, high: i32) -> i32 {
    at.clamp(low, (high - length).max(low))
}

fn inside((x, y): Point, (width, height): Size, area: Rect) -> Point {
    (
        kept(x, width, area.left, area.right()),
        kept(y, height, area.top, area.bottom()),
    )
}

pub fn by_pointer(pointer: Point, size: Size, area: Rect, gap: i32) -> Point {
    let side = |at: i32, length: i32, end: i32| {
        if at + gap + length > end {
            at - gap - length
        } else {
            at + gap
        }
    };
    let at = (
        side(pointer.0, size.0, area.right()),
        side(pointer.1, size.1, area.bottom()),
    );
    inside(at, size, area)
}

pub fn centered(size: Size, area: Rect) -> Point {
    let at = (
        area.left + (area.width - size.0) / 2,
        area.top + (area.height - size.1) / 3,
    );
    inside(at, size, area)
}

pub fn beside_flyout(flyout: Rect, at: Point, size: Size, area: Rect, gap: i32) -> Point {
    let (x, y) = at;
    let overlaps = x < flyout.right()
        && x + size.0 > flyout.left
        && y < flyout.bottom()
        && y + size.1 > flyout.top;
    if !overlaps {
        return at;
    }
    let (fit_x, fit_y) = inside(at, size, area);
    if flyout.right() + gap + size.0 <= area.right() {
        (flyout.right() + gap, fit_y)
    } else if flyout.left - gap - size.0 >= area.left {
        (flyout.left - gap - size.0, fit_y)
    } else if flyout.top - gap - size.1 >= area.top {
        (fit_x, flyout.top - gap - size.1)
    } else {
        at
    }
}

pub fn place(anchor: Anchor, (width, height): (f64, f64), spot: Spot) -> Rect {
    let size = (
        scaled(width, spot.scale).min(spot.work.width).max(1),
        scaled(height, spot.scale).min(spot.work.height).max(1),
    );
    let gap = scaled(POINTER_GAP, spot.scale);
    let at = match (anchor, spot.pointer) {
        (Anchor::At(at), _) => inside(at, size, spot.work),
        (Anchor::Pointer, Some(pointer)) => by_pointer(pointer, size, spot.work, gap),
        _ => centered(size, spot.work),
    };
    let (left, top) = match spot.flyout {
        Some(flyout) => beside_flyout(flyout, at, size, spot.work, gap),
        None => at,
    };
    Rect::new(left, top, size.0, size.1)
}
