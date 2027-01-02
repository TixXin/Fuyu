use super::settings::{ALONG_RANGE, Density, StripLook, WingEdge, WingSettings};
use crate::place::{Area, Edge, Rect, is_outer};

pub const SLACK: f64 = 14.0;
const HANDLE_REACH: (f64, f64) = (SLACK, 24.0);
const STRIP_PADDING: f64 = 18.0;
const SHORTEST_STRIP: f64 = 84.0;
const NARROWEST: i32 = 12;
const SHORTEST: i32 = 48;
const CENTRE_PULL: f64 = 0.025;

impl WingEdge {
    const fn edge(self) -> Edge {
        match self {
            Self::Left => Edge::Left,
            Self::Right => Edge::Right,
        }
    }
}

pub fn screen_for(edge: WingEdge, primary: usize, frames: &[Rect]) -> Option<usize> {
    let outer = |index: &usize| is_outer(edge.edge(), frames[*index], frames.iter().copied());
    let primary = if primary < frames.len() { primary } else { 0 };
    if frames.is_empty() {
        return None;
    }
    if outer(&primary) {
        return Some(primary);
    }
    let others = (0..frames.len()).filter(outer);
    let farthest = match edge {
        WingEdge::Left => others.min_by_key(|index| frames[*index].left),
        WingEdge::Right => others.max_by_key(|index| frames[*index].right()),
    };
    farthest.or(Some(primary))
}

pub fn seat(edge: WingEdge, work: Rect, scale: f64, size: (f64, f64), along: f64) -> Rect {
    let whole = |side: f64, least: i32, most: i32| {
        ((side * scale).round() as i32).clamp(least, most.max(least))
    };
    let width = whole(size.0, NARROWEST, work.width);
    let height = whole(size.1, SHORTEST, work.height);
    let left = match edge {
        WingEdge::Left => work.left,
        WingEdge::Right => work.right() - width,
    };
    let middle = f64::from(work.top) + along * f64::from(work.height);
    let lowest = work.bottom() - height;
    let top = (middle - f64::from(height) / 2.0).round() as i32;
    Rect::new(left, top.min(lowest).max(work.top), width, height)
}

pub fn handle_size(settings: &WingSettings) -> (f64, f64) {
    (
        settings.handle_width + HANDLE_REACH.0,
        settings.handle_height + HANDLE_REACH.1,
    )
}

pub fn strip_size(count: usize, settings: &WingSettings) -> (f64, f64) {
    if count == 0 || !settings.strip {
        return (0.0, 0.0);
    }
    let compact = settings.density == Density::Compact;
    let (width, row) = match (settings.strip_look, compact) {
        (StripLook::Icon, true) => (46.0, 36.0),
        (StripLook::Icon, false) => (52.0, 40.0),
        (StripLook::Label, true) => (58.0, 48.0),
        (StripLook::Label, false) => (66.0, 54.0),
    };
    let gap = if compact { 3.0 } else { 5.0 };
    let count = count as f64;
    let height = count * row + (count - 1.0) * gap + STRIP_PADDING;
    (width, height.clamp(SHORTEST_STRIP, settings.drawer_height))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pieces {
    pub window: (f64, f64),
    pub drawer: Area,
    pub strip: Option<Area>,
}

pub fn pieces(edge: WingEdge, count: usize, settings: &WingSettings, room: (f64, f64)) -> Pieces {
    let strip = strip_size(count, settings);
    let beside = if strip.0 > 0.0 {
        strip.0 + settings.gap
    } else {
        0.0
    };
    let height = (settings.drawer_height + 2.0 * SLACK).min(room.1).max(0.0);
    let width = (settings.drawer_width + beside + 2.0 * SLACK).min(room.0).max(0.0);
    let tall = (height - 2.0 * SLACK).max(0.0);
    let wide = (width - beside - 2.0 * SLACK).max(0.0);
    let strip_height = strip.1.min(tall);
    let strip_top = (height - strip_height) / 2.0;
    let (drawer_left, strip_left) = match edge {
        WingEdge::Left => (SLACK + beside, SLACK),
        WingEdge::Right => (SLACK, (width - SLACK - strip.0).max(0.0)),
    };
    Pieces {
        window: (width, height),
        drawer: Area::new(drawer_left, SLACK, wide, tall),
        strip: (strip.0 > 0.0).then(|| Area::new(strip_left, strip_top, strip.0.min(width), strip_height)),
    }
}

impl Pieces {
    pub fn holds(&self, edge: WingEdge, drawn: bool, at: (f64, f64)) -> bool {
        let bridge = |piece: Area| match edge {
            WingEdge::Left => Area::new(0.0, piece.top, piece.right(), piece.height),
            WingEdge::Right => Area::new(
                piece.left,
                piece.top,
                self.window.0 - piece.left,
                piece.height,
            ),
        };
        let strip = self.strip.is_some_and(|strip| {
            let gap = match edge {
                WingEdge::Left => (strip.left, self.drawer.left),
                WingEdge::Right => (self.drawer.right(), strip.right()),
            };
            let joined = Area::new(gap.0, strip.top, gap.1 - gap.0, strip.height);
            bridge(strip).contains(at) || drawn && joined.contains(at)
        });
        let alone = self.strip.is_none();
        let drawer = if alone {
            bridge(self.drawer)
        } else {
            self.drawer
        };
        strip || drawn && drawer.contains(at)
    }
}

pub fn dragged(from: f64, moved: f64, work_height: f64) -> f64 {
    let along = from + moved / work_height.max(1.0);
    let along = along.clamp(ALONG_RANGE.0, ALONG_RANGE.1);
    if (along - 0.5).abs() < CENTRE_PULL {
        0.5
    } else {
        (along * 1_000.0).round() / 1_000.0
    }
}
