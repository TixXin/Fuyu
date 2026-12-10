#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const MARGIN: f64 = 24.0;

pub(crate) fn fit(wanted: (f64, f64), min: (f64, f64), work: Rect, scale: f64) -> (f64, f64) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let room = |length: f64, wanted: f64, min: f64| wanted.min(length / scale - MARGIN * 2.0).max(min);
    (room(work.width, wanted.0, min.0), room(work.height, wanted.1, min.1))
}

fn along(start: f64, length: f64, parent_start: f64, parent_length: f64, own: f64) -> f64 {
    let centered = parent_start + (parent_length - own) / 2.0;
    let end = start + length - own;
    if end < start {
        start
    } else {
        centered.clamp(start, end)
    }
}

pub(crate) fn place(parent: Rect, work: Rect, size: (f64, f64)) -> (i32, i32) {
    let x = along(work.x, work.width, parent.x, parent.width, size.0);
    let y = along(work.y, work.height, parent.y, parent.height, size.1);
    (x.round() as i32, y.round() as i32)
}
