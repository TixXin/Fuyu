use super::{Area, Edge};
use crate::{number::round_half_up, open::linger::Bounds};

pub const FREE_SNAP: f64 = 10.0;
pub const PRESET_SNAP: f64 = 28.0;
pub const EDGE_DWELL: std::time::Duration = std::time::Duration::from_millis(80);
const MIN_GAP: f64 = 40.0;
const EDGE: f64 = 10.0;
const OUTSIDE: f64 = 4.0;
pub const REACH: f64 = 12.0;
const NEARBY: f64 = 80.0;
const CLEAR: f64 = 40.0;
const QUIET: f64 = 0.55;
const CORNER_WIDTH: f64 = 26.0;
const CORNER_HEIGHT: f64 = 22.0;
const GRAB_ZONE: f64 = 40.0;
const GRAB_WIDTH: f64 = 60.0;
const GRAB_GAP: f64 = 56.0;
const KNOB_ZONE: f64 = 70.0;
const CAP_ZONE: f64 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Least,
    Compact,
    Usual,
    Wide,
    Tall,
    Most,
    Wider,
    Widest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detent {
    pub at: f64,
    pub stop: Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub least: f64,
    pub most: f64,
}

impl Limits {
    fn keep(self, value: f64) -> f64 {
        value.max(self.least).min(self.most)
    }
}

fn pick(wanted: &[(f64, Stop)], limits: Limits, gap: f64) -> Vec<Detent> {
    let mut kept: Vec<Detent> = Vec::new();
    for &(at, stop) in wanted {
        let outside = at < limits.least || at > limits.most;
        if outside || kept.iter().any(|other| (other.at - at).abs() < gap) {
            continue;
        }
        kept.push(Detent { at, stop });
    }
    kept.sort_by(|a, b| a.at.total_cmp(&b.at));
    kept
}

pub fn width_detents(usual: f64, limits: Limits) -> Vec<Detent> {
    let wanted = [
        (usual, Stop::Usual),
        (limits.least, Stop::Least),
        (limits.most, Stop::Most),
        (640.0, Stop::Compact),
        (1_040.0, Stop::Wide),
    ];
    pick(&wanted, limits, MIN_GAP)
}

pub fn height_detents(usual: f64, limits: Limits) -> Vec<Detent> {
    let wanted = [
        (usual, Stop::Usual),
        (limits.least, Stop::Least),
        (limits.most, Stop::Most),
        (560.0, Stop::Tall),
    ];
    pick(&wanted, limits, MIN_GAP)
}

pub fn bar_detents(limits: Limits) -> Vec<Detent> {
    let wanted = [
        (0.0, Stop::Usual),
        (limits.least, Stop::Least),
        (limits.most, Stop::Most),
        (60.0, Stop::Wider),
        (120.0, Stop::Widest),
    ];
    pick(&wanted, limits, MIN_GAP)
}

pub fn wing_detents(usual: f64, limits: Limits) -> Vec<Detent> {
    let wanted = [
        (usual, Stop::Usual),
        (limits.most, Stop::Most),
        (usual + 30.0, Stop::Wider),
    ];
    pick(&wanted, limits, MIN_GAP / 2.0)
}

pub fn snap(value: f64, detents: &[Detent]) -> (f64, Option<Stop>) {
    let away = |detent: &Detent| (detent.at - value).abs();
    detents
        .iter()
        .filter(|detent| away(detent) <= FREE_SNAP)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .map_or((value, None), |detent| (detent.at, Some(detent.stop)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetSize {
    Compact,
    Usual,
    Large,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub size: PresetSize,
    pub width: f64,
    pub height: f64,
}

pub fn panel_presets(usual: (f64, f64), width: Limits, height: Limits) -> [Preset; 3] {
    let fitted = |size, wide, tall| Preset {
        size,
        width: width.keep(wide),
        height: height.keep(tall),
    };
    [
        fitted(PresetSize::Compact, width.least, height.least),
        fitted(PresetSize::Usual, usual.0, usual.1),
        fitted(PresetSize::Large, 1_040.0, 560.0),
    ]
}

pub fn snap_preset(width: f64, height: f64, presets: &[Preset]) -> Option<Preset> {
    let away = |preset: &Preset| (width - preset.width).hypot(height - preset.height);
    presets
        .iter()
        .filter(|preset| away(preset) <= PRESET_SNAP)
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .copied()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarWidth {
    Fitting,
    Fixed(f64),
}

pub fn bar_width(wanted: f64, natural: Option<f64>, (least, most): (f64, f64)) -> BarWidth {
    let fits = natural.is_some_and(|natural| {
        (wanted - natural).abs() <= FREE_SNAP || natural < least && wanted < f64::midpoint(natural, least)
    });
    if fits { BarWidth::Fitting } else { BarWidth::Fixed(wanted.round().clamp(least, most)) }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide<T> {
    pub of: T,
    pub strength: f64,
    pub on: bool,
}

fn guides<T: Copy>(all: &[T], is_usual: impl Fn(&T) -> bool, away: impl Fn(&T) -> f64) -> Vec<Guide<T>> {
    let made = |of: &T, strength| Guide { of: *of, strength, on: away(of) < 0.5 };
    let usual = all.iter().find(|one| is_usual(one)).map(|one| made(one, QUIET));
    let nearest = all.iter().filter(|one| !is_usual(one)).min_by(|a, b| away(a).total_cmp(&away(b)));
    let near = nearest.filter(|one| away(one) < NEARBY).map(|one| made(one, ((NEARBY - away(one)) / CLEAR).min(1.0)));
    usual.into_iter().chain(near).collect()
}

pub fn detent_guides(value: f64, detents: &[Detent]) -> Vec<Guide<Detent>> {
    guides(detents, |detent| detent.stop == Stop::Usual, |detent| (detent.at - value).abs())
}

pub fn preset_guides(width: f64, height: f64, presets: &[Preset]) -> Vec<Guide<Preset>> {
    let away = |preset: &Preset| (preset.width - width).hypot(preset.height - height);
    guides(presets, |preset| preset.size == PresetSize::Usual, away)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Left,
    Right,
    Free,
    LeftCorner,
    RightCorner,
    Grab,
    Top,
    TopLeft,
    TopRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Sideways,
    Upright,
    Falling,
    Rising,
    Move,
}

impl Handle {
    pub fn waits(self) -> bool {
        matches!(self, Self::Left | Self::Right | Self::Free | Self::Top)
    }

    pub fn lifts(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }

    pub fn is_corner(self) -> bool {
        matches!(self, Self::LeftCorner | Self::RightCorner | Self::TopLeft | Self::TopRight)
    }

    pub fn is_left(self) -> bool {
        matches!(self, Self::Left | Self::LeftCorner | Self::TopLeft)
    }

    pub fn across_from(self) -> Self {
        match self {
            Self::Top => Self::Free,
            Self::TopLeft => Self::LeftCorner,
            Self::TopRight => Self::RightCorner,
            other => other,
        }
    }

    pub fn pointer(self, flipped: bool) -> Pointer {
        match (self, flipped) {
            (Self::Grab, _) => Pointer::Move,
            (Self::Free | Self::Top, _) => Pointer::Upright,
            (Self::TopLeft, _) => Pointer::Falling,
            (Self::TopRight, _) => Pointer::Rising,
            (Self::Left | Self::Right, _) => Pointer::Sideways,
            (Self::LeftCorner, false) | (Self::RightCorner, true) => Pointer::Rising,
            (Self::LeftCorner, true) | (Self::RightCorner, false) => Pointer::Falling,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grips {
    Bar,
    Panel { flipped: bool, wall: Option<Edge>, both: bool },
}

impl Grips {
    pub fn flipped(self) -> bool {
        matches!(self, Self::Panel { flipped: true, .. })
    }

    pub fn reach(self) -> Bounds {
        let Self::Panel { flipped, wall, both } = self else { return Bounds::default() };
        let side = |reaches: bool| if reaches { REACH } else { 0.0 };
        Bounds {
            left: side(wall != Some(Edge::Left)),
            top: side(flipped || both),
            right: side(wall != Some(Edge::Right)),
            bottom: side(!flipped),
        }
    }

    pub fn pulled_in(self, (x, y): (f64, f64), (width, height): (f64, f64)) -> Option<(f64, f64)> {
        let reach = self.reach();
        let near = (-reach.left..width + reach.right).contains(&x) && (-reach.top..height + reach.bottom).contains(&y);
        near.then(|| (x.clamp(0.0, (width - 0.5).max(0.0)), y.clamp(0.0, (height - 0.5).max(0.0))))
    }

    fn free_top(self, height: f64, depth: f64) -> f64 {
        if self.flipped() { 0.0 } else { height - depth }
    }

    pub fn regions(self, (width, height): (f64, f64)) -> impl Iterator<Item = (Handle, Area)> {
        let (wall, corner) = match self {
            Self::Bar => (None, 0.0),
            Self::Panel { wall, .. } => (wall, CORNER_HEIGHT.min(height)),
        };
        let both = matches!(self, Self::Panel { both: true, .. });
        let left = wall != Some(Edge::Left);
        let right = wall != Some(Edge::Right);
        let inset = CORNER_WIDTH.min(width / 2.0);
        let strip = EDGE.min(inset);
        let depth = EDGE.min(height);
        let side_top = if self.flipped() || both { corner } else { 0.0 };
        let corners = if both { 2.0 * corner } else { corner };
        let side = |x| Area::new(x, side_top, strip, height - corners);
        let knob = |x| Area::new(x, self.free_top(height, corner), inset, corner);
        let grab = GRAB_WIDTH.min(width - 2.0 * inset);
        let middle = (width - grab) / 2.0;
        let free = |x, length| Area::new(x, self.free_top(height, depth), length, depth);
        let panel = self != Self::Bar;
        [
            (left, Handle::Left, side(0.0)),
            (right, Handle::Right, side(width - strip)),
            (left, Handle::LeftCorner, knob(0.0)),
            (right, Handle::RightCorner, knob(width - inset)),
            (panel, Handle::Free, free(inset, middle - inset)),
            (panel, Handle::Grab, free(middle, grab)),
            (panel, Handle::Free, free(middle + grab, middle - inset)),
            (both && left, Handle::TopLeft, Area::new(0.0, 0.0, inset, corner)),
            (both && right, Handle::TopRight, Area::new(width - inset, 0.0, inset, corner)),
            (both, Handle::Top, Area::new(inset, 0.0, width - 2.0 * inset, depth)),
        ]
        .into_iter()
        .filter_map(|(enabled, handle, area)| {
            (enabled && area.width > 0.0 && area.height > 0.0).then_some((handle, area))
        })
    }

    pub fn hit(self, (x, y): (f64, f64), size: (f64, f64)) -> Option<Handle> {
        self.regions(size).find_map(|(handle, area)| {
            let inside = (area.left..area.right()).contains(&x)
                && (area.top..area.bottom()).contains(&y);
            inside.then_some(handle)
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    pub near: Vec<Handle>,
    pub edge: Option<Handle>,
}

fn on_island(at: (f64, f64), size: (f64, f64)) -> bool {
    let within = |at: f64, length: f64| at >= -OUTSIDE && at <= length + OUTSIDE;
    within(at.0, size.0) && within(at.1, size.1)
}

fn picked<const N: usize>(near: [(bool, Handle); N]) -> Vec<Handle> {
    near.into_iter()
        .filter_map(|(near, handle)| near.then_some(handle))
        .collect()
}

pub fn bar_zone(at: (f64, f64), size: (f64, f64)) -> Zone {
    if !on_island(at, size) {
        return Zone::default();
    }
    let (left, right) = (at.0, size.0 - at.0);
    let edge = Grips::Bar.hit(at, size);
    let near = picked([
        (left < CAP_ZONE, Handle::Left),
        (right < CAP_ZONE, Handle::Right),
    ]);
    Zone { near, edge }
}

pub fn panel_zone(at: (f64, f64), size: (f64, f64), flipped: bool) -> Zone {
    if !on_island(at, size) {
        return Zone::default();
    }
    let (left, right) = (at.0, size.0 - at.0);
    let grips = Grips::Panel { flipped, wall: None, both: false };
    let free = (at.1 - grips.free_top(size.1, 0.0)).abs();
    let off_middle = (at.0 - size.0 / 2.0).abs();
    let near = picked([
        (
            free < GRAB_ZONE && off_middle < (size.0 / 2.0 - KNOB_ZONE).max(60.0),
            Handle::Grab,
        ),
        (free < KNOB_ZONE && left < KNOB_ZONE, Handle::LeftCorner),
        (free < KNOB_ZONE && right < KNOB_ZONE, Handle::RightCorner),
    ]);
    let edge = grips.hit(at, size).filter(|handle| match handle {
        Handle::Left | Handle::Right => true,
        Handle::Free => off_middle > GRAB_GAP,
        _ => false,
    });
    Zone { near, edge }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    pub handle: Handle,
    pub flipped: bool,
    pub per_unit: f64,
    pub from: (f64, f64),
}

impl Pull {
    pub fn grown(self, at: (f64, f64)) -> (f64, f64) {
        self.grown_from(at, false)
    }

    pub fn grown_from(self, at: (f64, f64), against_wall: bool) -> (f64, f64) {
        let side = match self.handle {
            Handle::Left | Handle::LeftCorner => -1.0,
            Handle::Right | Handle::RightCorner | Handle::Grab => 1.0,
            _ => 0.0,
        };
        let down = if self.flipped {
            self.from.1 - at.1
        } else {
            at.1 - self.from.1
        };
        let taller = matches!(
            self.handle,
            Handle::Free | Handle::Grab | Handle::LeftCorner | Handle::RightCorner
        );
        let sides = if against_wall { 1.0 } else { 2.0 };
        let width = side * sides * (at.0 - self.from.0) / self.per_unit;
        let height = if taller { down / self.per_unit } else { 0.0 };
        (round_half_up(width), round_half_up(height))
    }
}
