use std::time::{Duration, Instant};

use fuyu_system_input::pointer::PointerAt;

const DRAG: u32 = 6;

type Point = (i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gesture {
    pub from: Point,
    pub to: Point,
}

#[derive(Default)]
pub struct Gestures {
    was_down: Option<bool>,
    pressed: Option<Point>,
    clicked: Option<(Instant, Point)>,
}

impl Gestures {
    pub fn feed(&mut self, at: PointerAt, now: Instant, double: Duration) -> Option<Gesture> {
        let to = (at.x, at.y);
        let was_down = self.was_down.replace(at.left_down);
        if at.left_down {
            if was_down == Some(false) {
                self.pressed = Some(to);
            }
            return None;
        }
        let from = self.pressed.take()?;
        if far(from, to) {
            self.clicked = None;
            return Some(Gesture { from, to });
        }
        let again = self
            .clicked
            .replace((now, to))
            .is_some_and(|(then, before)| now.duration_since(then) <= double && !far(before, to));
        again.then_some(Gesture { from, to })
    }
}

fn far(one: Point, other: Point) -> bool {
    one.0.abs_diff(other.0) > DRAG || one.1.abs_diff(other.1) > DRAG
}
