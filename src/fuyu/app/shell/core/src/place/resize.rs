use crate::number::round_half_up;

pub const FREE_SNAP: f64 = 10.0;
pub const PRESET_SNAP: f64 = 28.0;
const MIN_GAP: f64 = 40.0;
const EDGE: f64 = 10.0;
const OUTSIDE: f64 = 4.0;
const CORNER_GAP: f64 = 26.0;
const GRAB_ZONE: f64 = 40.0;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Left,
    Right,
    Free,
    LeftCorner,
    RightCorner,
    Grab,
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
    pub fn pointer(self, flipped: bool) -> Pointer {
        match (self, flipped) {
            (Self::Grab, _) => Pointer::Move,
            (Self::Free, _) => Pointer::Upright,
            (Self::Left | Self::Right, _) => Pointer::Sideways,
            (Self::LeftCorner, false) | (Self::RightCorner, true) => Pointer::Rising,
            (Self::LeftCorner, true) | (Self::RightCorner, false) => Pointer::Falling,
        }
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
    let edge = if left < EDGE {
        Some(Handle::Left)
    } else {
        (right < EDGE).then_some(Handle::Right)
    };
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
    let free = if flipped { at.1 } else { size.1 - at.1 };
    let off_middle = (at.0 - size.0 / 2.0).abs();
    let near = picked([
        (
            free < GRAB_ZONE && off_middle < (size.0 / 2.0 - KNOB_ZONE).max(60.0),
            Handle::Grab,
        ),
        (free < KNOB_ZONE && left < KNOB_ZONE, Handle::LeftCorner),
        (free < KNOB_ZONE && right < KNOB_ZONE, Handle::RightCorner),
    ]);
    let edge = if free > CORNER_GAP && left < EDGE {
        Some(Handle::Left)
    } else if free > CORNER_GAP && right < EDGE {
        Some(Handle::Right)
    } else {
        let on_edge =
            free < EDGE && left > CORNER_GAP && right > CORNER_GAP && off_middle > GRAB_GAP;
        on_edge.then_some(Handle::Free)
    };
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
        let side = match self.handle {
            Handle::Left | Handle::LeftCorner => -1.0,
            Handle::Right | Handle::RightCorner => 1.0,
            Handle::Free | Handle::Grab => 0.0,
        };
        let down = if self.flipped {
            self.from.1 - at.1
        } else {
            at.1 - self.from.1
        };
        let taller = matches!(
            self.handle,
            Handle::Free | Handle::LeftCorner | Handle::RightCorner
        );
        let width = side * 2.0 * (at.0 - self.from.0) / self.per_unit;
        let height = if taller { down / self.per_unit } else { 0.0 };
        (round_half_up(width), round_half_up(height))
    }
}
