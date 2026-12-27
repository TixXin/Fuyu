use std::ops::Range;

use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;

use super::{blocks::{Block, Room}, picture::{Pick, Picture}};
use crate::Still;

const CORNER: f64 = 24.0;
const FOOT: f64 = 60.0;
const BEND: f64 = 72.0;
const BESIDE: f64 = 20.0;
const RIM: f64 = 2.0;
const LEDGE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pin {
    share: f64,
    shift: f64,
}

struct Piece {
    layer: Retained<CALayer>,
    across: [Pin; 2],
    down: [Pin; 2],
    least: f64,
    is_sheet: bool,
}

pub(super) struct Ring {
    pub(super) layer: Retained<CALayer>,
    across: [Pin; 2],
    down: [Pin; 2],
}

pub(super) struct Slide {
    pub(super) group: Retained<CALayer>,
    pieces: Vec<Piece>,
    pub(super) blocks: Vec<Block>,
    pub(super) pane: Retained<CALayer>,
    view: ([Pin; 2], [Pin; 2]),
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

        let mut pieces = Vec::with_capacity(4);
        let column = picture.calm_column(left..across.end - dots(CORNER), &(down.start + 2..top), Pick::Longest);
        pieces.push(Piece {
            layer: picture.piece(&across, &(down.start..top), &column, &(down.start + 1..down.start + 2)),
            across: [near(0.0), far(0.0)],
            down: [near(0.0), near(still.top)],
            least: 0.0,
            is_sheet: false,
        });
        let high = |down: &Range<usize>| down.len() as f64 / scale;
        let foot = down.end.saturating_sub(dots(FOOT)).max(top + 1);
        for (side, pins) in [(across.start..left, [near(0.0), near(still.left)]), (right..across.end, [far(-still.right), far(0.0)])] {
            if side.is_empty() {
                continue;
            }
            let row = picture.calm_row(&side, top..foot, Pick::Last);
            let column = side.start.midpoint(side.end);
            let column = column..column + 1;
            let (list, last) = (top..foot, foot..down.end);
            let foot_high = high(&last);
            pieces.push(Piece {
                layer: picture.piece(&side, &list, &column, &row), across: pins, down: [near(still.top), far(-foot_high)], least: high(&list), is_sheet: false,
            });
            pieces.push(Piece {
                layer: picture.piece(&side, &last, &column, &(foot..foot + 1)), across: pins, down: [far(-foot_high), far(0.0)], least: 0.0, is_sheet: false,
            });
        }
        let middle = left.midpoint(right);
        let inner = top + dots(CORNER)..floor;
        let ground = picture.dot(left + dots(BESIDE), inner.start);
        let left_rim = picture.blank_column(left + dots(BESIDE)..middle, &inner, ground, Pick::First);
        let right_rim = picture.blank_column(middle..right - dots(BESIDE), &inner, ground, Pick::Last);
        let from = left_rim.map_or(left + dots(BESIDE), |rim| rim.start);
        let to = right_rim.map_or(right - dots(BESIDE), |rim| rim.end - 1);
        let row = |across: &Range<usize>| picture.calm_row(across, inner.clone(), Pick::Longest);
        let (sheet, edge) = (left..from + 2, to..right);
        let edge_wide = high(&edge);
        for (side, column, pins) in [
            (sheet, from..from + 1, [near(still.left), far(-still.right)]),
            (edge, to..to + 1, [far(-still.right - edge_wide), far(-still.right)]),
        ] {
            pieces.push(Piece {
                layer: picture.piece(&side, &(top..down.end), &column, &row(&side)), across: pins, down: [near(still.top), far(0.0)], least: 0.0, is_sheet: true,
            });
        }
        let blocks = Block::all(picture, &Room { across: from..to, down: top + dots(RIM)..down.end - dots(LEDGE) });
        let pane = CALayer::new();
        pane.setMasksToBounds(true);
        for block in &blocks {
            pane.addSublayer(&block.layer);
        }
        let group = CALayer::new();
        for piece in &pieces {
            group.addSublayer(&piece.layer);
        }
        group.addSublayer(&pane);
        Self { group, pieces, blocks, pane, view: ([near(still.left), far(-still.right)], [near(still.top + RIM), far(-LEDGE)]) }
    }

    pub(super) fn view(&self, window: NSRect) -> NSRect {
        place(self.view.0, self.view.1, window)
    }

    pub(super) fn each(&self, mut work: impl FnMut(&CALayer, &dyn Fn(NSRect) -> NSRect)) {
        for piece in &self.pieces {
            work(&piece.layer, &|window| {
                let mut frame = place(piece.across, piece.down, window);
                let short = (piece.least - frame.size.height).max(0.0);
                frame.origin.y -= short;
                frame.size.height += short;
                frame
            });
        }
    }

    pub(super) fn backs(&self) -> impl Iterator<Item = (&CALayer, bool)> {
        self.pieces.iter().map(|piece| (&*piece.layer, piece.is_sheet))
    }

    pub(super) fn floor(window: NSRect) -> f64 {
        window.size.height - LEDGE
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
        for wide in [600.0, 1120.0, 1360.5] {
            let window = NSRect::new(NSPoint::new(10.0, 20.0), NSSize::new(wide, 700.0));
            let side = place([near(-30.0), near(252.0)], [near(52.0), far(40.0)], window);
            let left = place([near(252.0), far(-200.0)], [near(52.0), far(40.0)], window);
            let right = place([far(-200.0), far(30.0)], [near(52.0), far(40.0)], window);
            assert_eq!(side.origin.x + side.size.width, left.origin.x);
            assert_eq!(left.origin.x + left.size.width, right.origin.x);
            assert_eq!(right.origin.x + right.size.width, 10.0 + wide + 30.0);
            assert_eq!((left.origin.y, left.size.height), (-20.0, 688.0));
        }
    }
}
