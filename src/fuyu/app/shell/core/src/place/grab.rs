use std::time::Duration;

use super::types::Rect;

pub const DRAG_SLOP: f64 = 4.0;
pub const DRAG_HOLD: Duration = Duration::from_millis(300);

pub fn starts_drag(pressed: (f64, f64), now: (f64, f64)) -> bool {
    (now.0 - pressed.0).hypot(now.1 - pressed.1) > DRAG_SLOP
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grab {
    across: f64,
    down: f64,
}

impl Grab {
    pub fn of(cursor: (f64, f64), window: Rect, scale: f64) -> Self {
        let scale = scale.max(0.1);
        Self {
            across: (cursor.0 - f64::from(window.left)) / scale,
            down: (cursor.1 - f64::from(window.top)) / scale,
        }
    }

    pub fn origin(self, cursor: (f64, f64), scale: f64) -> (i32, i32) {
        (
            (cursor.0 - self.across * scale).round() as i32,
            (cursor.1 - self.down * scale).round() as i32,
        )
    }
}
