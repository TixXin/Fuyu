use super::{pill::ChipRules, room::AUTO_WING_MAX};

pub const LEAST_PER_WING: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pair<T> {
    pub left: T,
    pub right: T,
}

impl<T> Pair<T> {
    pub fn new(left: T, right: T) -> Self {
        Self { left, right }
    }

    pub fn get(&self, side: Side) -> &T {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn get_mut(&mut self, side: Side) -> &mut T {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WingItem {
    pub width: f64,
    pub movable: bool,
    pub keep: bool,
}

impl WingItem {
    pub fn fixed(width: f64) -> Self {
        Self {
            width,
            ..Self::default()
        }
    }

    pub fn movable(width: f64) -> Self {
        Self {
            width,
            movable: true,
            keep: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wing {
    pub items: Vec<WingItem>,
    pub capacity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub from: Side,
    pub index: usize,
    pub width: f64,
}

pub type Lanes = Pair<Vec<Entry>>;

fn drawn(lane: &[Entry]) -> usize {
    lane.iter().filter(|entry| entry.width > 0.0).count()
}

pub fn balanced_lanes(left: &[f64], right: &[f64], least: usize) -> Lanes {
    let own = |from, widths: &[f64]| {
        widths
            .iter()
            .enumerate()
            .map(|(index, width)| Entry {
                from,
                index,
                width: *width,
            })
            .collect::<Vec<_>>()
    };
    let mut lanes = Pair::new(own(Side::Left, left), own(Side::Right, right));
    let (on_left, on_right) = (drawn(&lanes.left), drawn(&lanes.right));
    if on_left < least && on_right > least {
        for _ in 0..(least - on_left).min(on_right - least) {
            if let Some(at) = lanes.right.iter().position(|entry| entry.width > 0.0) {
                let entry = lanes.right.remove(at);
                lanes.left.push(entry);
            }
        }
    } else if on_right < least && on_left > least {
        for _ in 0..(least - on_right).min(on_left - least) {
            if let Some(at) = lanes.left.iter().rposition(|entry| entry.width > 0.0) {
                let entry = lanes.left.remove(at);
                lanes.right.insert(0, entry);
            }
        }
    }
    lanes
}

pub fn is_unbalanced(left: usize, right: usize, least: usize) -> bool {
    (left < least && right > least) || (right < least && left > least)
}

pub fn least_wing(lanes: &Lanes, reserved: Pair<f64>, rules: ChipRules, least: usize) -> f64 {
    let need = |side: Side| {
        let widths: Vec<f64> = lanes
            .get(side)
            .iter()
            .map(|entry| entry.width)
            .filter(|width| *width > 0.0)
            .take(least)
            .collect();
        reserved.get(side)
            + widths.iter().sum::<f64>()
            + rules.gap * widths.len().saturating_sub(1) as f64
    };
    let (left, right) = (need(Side::Left), need(Side::Right));
    let waiting = rules.force_chip
        || Side::BOTH
            .iter()
            .any(|side| drawn(lanes.get(*side)) > least);
    let with_chip = if waiting {
        left.min(right) + rules.chip + rules.gap
    } else {
        0.0
    };
    left.max(right).max(with_chip)
}

#[derive(Clone, Debug, PartialEq)]
pub struct WingFit {
    pub away: Pair<Vec<bool>>,
    pub moved: Pair<Vec<bool>>,
    pub chip: Option<Side>,
    pub used: Pair<f64>,
}

impl WingFit {
    pub fn waiting(&self, sizes: Pair<&[usize]>) -> usize {
        Side::BOTH
            .iter()
            .flat_map(|side| {
                self.away
                    .get(*side)
                    .iter()
                    .enumerate()
                    .filter(|(_, away)| **away)
                    .map(|(index, _)| sizes.get(*side).get(index).copied().unwrap_or(1))
            })
            .sum()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Used {
    width: f64,
    count: usize,
}

struct Packing<'a> {
    wings: &'a Pair<Wing>,
    capacity: Pair<f64>,
    gap: f64,
    everything: bool,
    shown: Pair<Vec<bool>>,
    moved: Pair<Vec<bool>>,
    room: Pair<Used>,
}

impl Packing<'_> {
    fn put(&mut self, entry: Entry, side: Side) {
        let room = *self.room.get(side);
        let gap = if room.count > 0 { self.gap } else { 0.0 };
        let width = room.width + entry.width + gap;
        if !self.everything && width > *self.capacity.get(side) {
            return;
        }
        *self.room.get_mut(side) = Used {
            width,
            count: room.count + 1,
        };
        self.shown.get_mut(entry.from)[entry.index] = true;
        self.moved.get_mut(entry.from)[entry.index] = entry.from != side;
    }

    fn is_shown(&self, entry: Entry) -> bool {
        self.shown.get(entry.from)[entry.index]
    }

    fn run(mut self, lanes: &Lanes) -> Self {
        let each = || {
            Side::BOTH
                .into_iter()
                .flat_map(|side| lanes.get(side).iter().map(move |entry| (*entry, side)))
        };
        let item = |wings: &Pair<Wing>, entry: Entry| wings.get(entry.from).items[entry.index];
        for (entry, side) in each() {
            if !self.is_shown(entry) && item(self.wings, entry).keep {
                self.put(entry, side);
            }
        }
        for (entry, side) in each() {
            if !self.is_shown(entry) {
                self.put(entry, side);
            }
        }
        for (entry, side) in each() {
            let returning = entry.from != side;
            if !self.is_shown(entry) && (returning || item(self.wings, entry).movable) {
                self.put(entry, side.other());
            }
        }
        self
    }

    fn free(&self, side: Side) -> f64 {
        self.wings.get(side).capacity - self.room.get(side).width
    }

    fn fits_chip(&self, side: Side, rules: ChipRules) -> bool {
        let gap = if self.room.get(side).count > 0 {
            rules.gap
        } else {
            0.0
        };
        self.free(side) >= rules.chip + gap
    }

    fn count(&self) -> usize {
        self.room.left.count + self.room.right.count
    }

    fn finish(self, chip: Option<Side>, rules: ChipRules) -> WingFit {
        let mut used = Pair::new(self.room.left.width, self.room.right.width);
        if let Some(side) = chip {
            let gap = if self.room.get(side).count > 0 {
                rules.gap
            } else {
                0.0
            };
            *used.get_mut(side) += rules.chip + gap;
        }
        let away = |shown: Vec<bool>| shown.into_iter().map(|shown| !shown).collect();
        WingFit {
            away: Pair::new(away(self.shown.left), away(self.shown.right)),
            moved: self.moved,
            chip,
            used,
        }
    }
}

fn pack<'a>(
    wings: &'a Pair<Wing>,
    lanes: &Lanes,
    capacity: Pair<f64>,
    rules: ChipRules,
) -> Packing<'a> {
    let empty = |wing: &Wing| wing.items.iter().map(|item| item.width <= 0.0).collect();
    let still = |wing: &Wing| vec![false; wing.items.len()];
    Packing {
        wings,
        capacity,
        gap: rules.gap,
        everything: !rules.auto,
        shown: Pair::new(empty(&wings.left), empty(&wings.right)),
        moved: Pair::new(still(&wings.left), still(&wings.right)),
        room: Pair::default(),
    }
    .run(lanes)
}

pub fn fit_wings(wings: &Pair<Wing>, rules: ChipRules, least: usize) -> WingFit {
    let widths = |wing: &Wing| wing.items.iter().map(|item| item.width).collect::<Vec<_>>();
    let lanes = balanced_lanes(&widths(&wings.left), &widths(&wings.right), least);
    let capacity = Pair::new(wings.left.capacity, wings.right.capacity);
    let first = pack(wings, &lanes, capacity, rules);
    let hidden = Side::BOTH
        .iter()
        .any(|side| first.shown.get(*side).contains(&false));
    if !hidden && !rules.force_chip {
        return first.finish(None, rules);
    }
    let preferred = if first.free(Side::Right) > first.free(Side::Left) {
        Side::Right
    } else {
        Side::Left
    };
    let with_chip = |side: Side| {
        let mut capacity = capacity;
        if rules.auto && !first.fits_chip(side, rules) {
            *capacity.get_mut(side) -= rules.chip + rules.gap;
        }
        pack(wings, &lanes, capacity, rules)
    };
    let best = with_chip(preferred);
    let other = with_chip(preferred.other());
    if other.count() > best.count() {
        other.finish(Some(preferred.other()), rules)
    } else {
        best.finish(Some(preferred), rules)
    }
}

pub fn auto_wing(wings: &Pair<Wing>, reserved: Pair<f64>, rules: ChipRules, set: f64) -> f64 {
    if set >= AUTO_WING_MAX {
        return set;
    }
    let widths = |wing: &Wing| wing.items.iter().map(|item| item.width).collect::<Vec<_>>();
    let lanes = balanced_lanes(&widths(&wings.left), &widths(&wings.right), LEAST_PER_WING);
    least_wing(&lanes, reserved, rules, usize::MAX).clamp(set, AUTO_WING_MAX)
}
