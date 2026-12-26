pub const CARD_EDGE: f64 = 8.0;
pub const CARD_OFFSET: f64 = 8.0;
const CURSOR_LEFT: f64 = 8.0;
const CURSOR_RIGHT: f64 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

pub fn card_left(center: f64, width: f64, room: Span, pointer: Option<f64>) -> f64 {
    let least = room.from + CARD_EDGE;
    let most = (room.to - width - CARD_EDGE).max(least);
    let left = (center - width / 2.0).clamp(least, most);
    let Some(pointer) = pointer else { return left };
    if left >= pointer + CURSOR_RIGHT || left + width <= pointer - CURSOR_LEFT {
        return left;
    }
    let before = pointer - CURSOR_LEFT - width;
    if before >= least {
        before
    } else {
        (pointer + CURSOR_RIGHT).clamp(least, most)
    }
}

pub fn card_top(anchor: Span, height: f64, window: f64) -> f64 {
    let below = anchor.to + CARD_OFFSET;
    let above = anchor.from - CARD_OFFSET - height;
    if below + height > window && above >= 0.0 {
        above
    } else {
        below
    }
}

pub fn card_top_inside(anchor: Span, height: f64, panel: Span) -> f64 {
    let below = anchor.to + CARD_OFFSET;
    let above = anchor.from - CARD_OFFSET - height;
    if below + height <= panel.to {
        return below;
    }
    if above >= panel.from {
        return above;
    }
    let lowest = (panel.to - height).max(panel.from);
    let more_above = anchor.from - CARD_OFFSET - panel.from > panel.to - below;
    if more_above { panel.from } else { lowest }
}
