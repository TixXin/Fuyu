use std::ops::Range;

use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use super::picture::{Pick, Picture};
use crate::Still;

const CORNER: f64 = 24.0;
const FOOT: f64 = 60.0;
const BEND: f64 = 72.0;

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

pub(super) struct Ring {
    pub(super) layer: Retained<CALayer>,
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

impl Ring {
    pub(super) fn around(picture: &Picture) -> Self {
        let (across, down) = picture.whole();
        let points = |dots: usize| dots as f64 / picture.scale;
        let bend = (BEND * picture.scale) as usize;
        let inner = |side: &Range<usize>| side.start + bend..side.end - bend;
        Self {
            layer: picture.piece(&across, &down, &inner(&picture.across), &inner(&picture.down)),
            across: [near(-points(picture.across.start)), far(points(across.end - picture.across.end))],
            down: [near(-points(picture.down.start)), far(points(down.end - picture.down.end))],
        }
    }

    pub(super) fn place(&self, window: NSRect) -> NSRect {
        place(self.across, self.down, window)
    }
}

impl Slide {
    pub(super) fn cut(picture: &Picture, still: Still) -> Self {
        let scale = picture.scale;
        let (across, down) = (picture.across.clone(), picture.down.clone());
        let dots = |points: f64| (points * scale).round() as usize;
        let top = down.start + dots(still.top);
        let floor = down.end.saturating_sub(dots(CORNER)).max(top + 1);
        let (left, right) = (across.start + dots(still.left), across.end - dots(still.right));
        let middle = left.midpoint(right);
        let half = Pin { share: 0.5, shift: (still.left - still.right) / 2.0 };

        let mut pieces = Vec::with_capacity(4);
        let column = picture.calm_column(left..across.end - dots(CORNER), &(down.start + 2..top), Pick::Longest);
        pieces.push(Piece {
            layer: picture.piece(&across, &(down.start..top), &column, &(down.start + 1..down.start + 2)),
            across: [near(0.0), far(0.0)],
            down: [near(0.0), near(still.top)],
        });
        let mut under = |across: Range<usize>, column: Range<usize>, row: &Range<usize>, pins: [Pin; 2]| pieces.push(Piece {
            layer: picture.piece(&across, &(top..down.end), &column, row),
            across: pins,
            down: [near(still.top), far(0.0)],
        });
        let foot = down.end.saturating_sub(dots(FOOT)).max(top + 1);
        for (side, pins) in [(across.start..left, [near(0.0), near(still.left)]), (right..across.end, [far(-still.right), far(0.0)])] {
            if side.is_empty() {
                continue;
            }
            let row = picture.calm_row(&side, top..foot, Pick::Last);
            let column = side.start.midpoint(side.end);
            under(side, column..column + 1, &row, pins);
        }
        let row = picture.calm_row(&(left + dots(CORNER)..right - dots(CORNER)), top + (floor - top) / 3..floor, Pick::Last);
        for (side, pins) in [(left..middle, [near(still.left), half]), (middle..right, [half, far(-still.right)])] {
            let column = picture.calm_column(side.start + 1..side.end - 1, &(top + dots(CORNER)..floor), Pick::Longest);
            under(side, column, &row, pins);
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
