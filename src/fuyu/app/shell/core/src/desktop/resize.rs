use super::{
    MARGIN, NARROWEST, SHORTEST, STEP, TALLEST, WIDEST,
    frame::{Canvas, Frame, grid},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grip {
    pub across: Option<Side>,
    pub down: Option<Side>,
}

fn pull(
    (start, length): (f64, f64),
    side: Option<Side>,
    by: f64,
    whole: f64,
    (least, most): (f64, f64),
) -> (f64, f64) {
    let by = if by.is_finite() { by } else { 0.0 };
    let end = start + length;
    let fitted = |wanted: f64, room: f64| {
        let room = ((room / STEP).floor() * STEP).min(most).max(least);
        grid(wanted).clamp(least, room)
    };
    match side {
        None => (start, length),
        Some(Side::End) => (start, fitted(length + by, whole - MARGIN - start)),
        Some(Side::Start) => {
            let length = fitted(length - by, end - MARGIN);
            ((end - length).max(MARGIN), length)
        }
    }
}

pub fn resized(from: Frame, grip: Grip, by: (f64, f64), canvas: Canvas) -> Frame {
    let (left, width) = pull(
        (from.left, from.width),
        grip.across,
        by.0,
        canvas.width,
        (NARROWEST, WIDEST),
    );
    let (top, height) = pull(
        (from.top, from.height),
        grip.down,
        by.1,
        canvas.height,
        (SHORTEST, TALLEST),
    );
    Frame::new(left, top, width, height)
}
