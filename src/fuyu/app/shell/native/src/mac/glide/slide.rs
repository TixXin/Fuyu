use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use super::picture::{Pick, Picture};
use crate::Still;

const CORNER: f64 = 24.0;
const FOOT: f64 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pin {
    share: f64,
    shift: f64,
}

struct Piece {
    layer: Retained<CALayer>,
    across: [Pin; 2],
    down: [Pin; 2],
}

pub(super) struct Slide {
    pub(super) group: Retained<CALayer>,
    pieces: Vec<Piece>,
}

impl Pin {
    fn at(self, length: f64) -> f64 {
        self.share * length + self.shift
    }
}

const fn near(shift: f64) -> Pin {
    Pin { share: 0.0, shift }
}

const fn far(shift: f64) -> Pin {
    Pin { share: 1.0, shift }
}

impl Slide {
    pub(super) fn cut(picture: &Picture, still: Still) -> Self {
        let scale = picture.scale;
        let (whole_across, whole_down) = picture.whole();
        let (across, down) = (picture.across.clone(), picture.down.clone());
        let points = |dots: usize| dots as f64 / scale;
        let dots = |points: f64| (points * scale).round() as usize;
        let around = [points(across.start), points(whole_across.end - across.end)];
        let below = points(whole_down.end - down.end);
        let top = down.start + dots(still.top);
        let floor = down.end.saturating_sub(dots(CORNER)).max(top + 1);
        let (left, right) = (across.start + dots(still.left), across.end - dots(still.right));
        let middle = left.midpoint(right);
        let half = Pin { share: 0.5, shift: (still.left - still.right) / 2.0 };
        let first = if still.left > 0.0 { left } else { 0 };
        let last = if still.right > 0.0 { right } else { whole_across.end };

        let mut pieces = Vec::with_capacity(4);
        let head = 0..top;
        let column = picture.calm_column(across.start + dots(still.left)..across.end - dots(CORNER), &(down.start + 2..top), Pick::Longest);
        let row = down.start + 1..down.start + 2;
        pieces.push(Piece {
            layer: picture.piece(&whole_across, &head, &column, &row),
            across: [near(-around[0]), far(around[1])],
            down: [near(-points(down.start)), near(still.top)],
        });
        let under = top..whole_down.end;
        let mut beside = |across: std::ops::Range<usize>, inside: std::ops::Range<usize>, pins: [Pin; 2]| {
            let row = picture.calm_row(&inside, top..down.end.saturating_sub(dots(FOOT)).max(top + 1), Pick::Last);
            let column = inside.start.midpoint(inside.end);
            pieces.push(Piece {
                layer: picture.piece(&across, &under, &(column..column + 1), &row),
                across: pins,
                down: [near(still.top), far(below)],
            });
        };
        if still.left > 0.0 {
            beside(0..left, across.start..left, [near(-around[0]), near(still.left)]);
        }
        if still.right > 0.0 {
            beside(right..whole_across.end, right..across.end, [far(-still.right), far(around[1])]);
        }
        let row = picture.calm_row(&(left + dots(CORNER)..right - dots(CORNER)), top + (floor - top) / 3..floor, Pick::Last);
        let inside = [left + 1..middle, middle..right.saturating_sub(1)];
        let halves = [(first..middle, near(if still.left > 0.0 { still.left } else { -around[0] }), half), (middle..last, half, far(if still.right > 0.0 { -still.right } else { around[1] }))];
        for ((across, from, to), inside) in halves.into_iter().zip(inside) {
            let column = picture.calm_column(inside, &(top + dots(CORNER)..floor), Pick::Longest);
            pieces.push(Piece {
                layer: picture.piece(&across, &under, &column, &row),
                across: [from, to],
                down: [near(still.top), far(below)],
            });
        }
        let group = CALayer::new();
        for piece in &pieces {
            group.addSublayer(&piece.layer);
        }
        Self { group, pieces }
    }

    pub(super) fn each(&self, mut work: impl FnMut(&CALayer, &dyn Fn(NSRect) -> NSRect)) {
        for piece in &self.pieces {
            work(&piece.layer, &|window| place(piece.across, piece.down, window));
        }
    }
}

fn place(across: [Pin; 2], down: [Pin; 2], window: NSRect) -> NSRect {
    let [left, right] = across.map(|pin| pin.at(window.size.width));
    let [top, bottom] = down.map(|pin| pin.at(window.size.height));
    NSRect::new(NSPoint::new(window.origin.x + left, window.origin.y + window.size.height - bottom), NSSize::new(right - left, bottom - top))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_meet_at_every_size() {
        let half = Pin { share: 0.5, shift: 126.0 };
        for wide in [600.0, 1120.0, 1360.5] {
            let window = NSRect::new(NSPoint::new(10.0, 20.0), NSSize::new(wide, 700.0));
            let side = place([near(-30.0), near(252.0)], [near(52.0), far(40.0)], window);
            let left = place([near(252.0), half], [near(52.0), far(40.0)], window);
            let right = place([half, far(30.0)], [near(52.0), far(40.0)], window);
            assert_eq!(side.origin.x + side.size.width, left.origin.x);
            assert_eq!(left.origin.x + left.size.width, right.origin.x);
            assert_eq!(right.origin.x + right.size.width, 10.0 + wide + 30.0);
            assert_eq!((left.origin.y, left.size.height), (-20.0, 688.0));
        }
    }
}
