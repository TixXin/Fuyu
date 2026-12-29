use super::{
    center::Zones,
    items::{Offered, Placement, Zone, arrange_indexed},
    pill::{ChipRules, TriPill},
    width::bare_width,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub offered: Offered,
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanRules {
    pub padding: f64,
    pub gap: f64,
    pub chip: f64,
    pub cap: f64,
    pub fixed: Option<f64>,
    pub width_extra: f64,
    pub shows_more: bool,
    pub lead: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub left: Vec<usize>,
    pub center: Vec<usize>,
    pub right: Vec<usize>,
    pub more: Vec<usize>,
    pub width: f64,
    pub line: f64,
    pub chip_on_left: bool,
    pub held: Option<Zone>,
}

impl PlanRules {
    pub(super) fn chip_room(&self) -> f64 {
        if self.shows_more {
            self.chip
        } else {
            -self.gap
        }
    }

    pub(super) fn lead_room(&self) -> f64 {
        if self.lead > 0.0 {
            self.lead.ceil() + self.gap
        } else {
            0.0
        }
    }
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
            && self.center.is_empty()
            && self.right.is_empty()
            && self.more.is_empty()
            && self.held.is_none()
    }

    pub fn hold(&mut self, index: usize) -> bool {
        let zones = [(Zone::Left, &mut self.left), (Zone::Center, &mut self.center), (Zone::Right, &mut self.right)];
        for (zone, list) in zones {
            if let Some(at) = list.iter().position(|&item| item == index) {
                list.remove(at);
                self.held = Some(zone);
                return true;
            }
        }
        false
    }

    pub fn keeps(&self, other: &Self) -> bool {
        self.left == other.left
            && self.center == other.center
            && self.right == other.right
            && self.more == other.more
    }
}

pub(super) fn zones(items: &[Measured], saved: &[Placement]) -> (Zones<usize>, Vec<usize>) {
    if items.is_empty() {
        return (Zones::default(), Vec::new());
    }
    let offered: Vec<Offered> = items.iter().map(|item| item.offered.clone()).collect();
    let (placements, sources) = arrange_indexed(&offered, saved);
    let mut zones = Zones::default();
    let mut more = Vec::new();
    for (placement, source) in placements.iter().zip(sources) {
        let Some(index) = source else {
            continue;
        };
        if placement.hidden {
            continue;
        }
        if placement.in_more {
            more.push(index);
        } else if items[index].width > 0.0 {
            match placement.zone {
                Zone::Left => zones.left.push(index),
                Zone::Center => zones.center.push(index),
                Zone::Right => zones.right.push(index),
            }
        }
    }
    (zones, more)
}

pub fn plan(items: &[Measured], saved: &[Placement], rules: PlanRules) -> Plan {
    let (zones, mut more) = zones(items, saved);
    let Zones {
        left,
        center,
        right,
    } = zones;
    let widths = |zone: &[usize]| -> Vec<f64> {
        zone.iter()
            .map(|index| items[*index].width.ceil())
            .collect()
    };
    let trailing_gap = if center.is_empty() { rules.gap } else { 0.0 };
    let capacity = rules.fixed.unwrap_or(rules.cap) - 2.0 * rules.padding + trailing_gap;
    let (left_widths, center_widths, right_widths) =
        (widths(&left), widths(&center), widths(&right));
    let pill = TriPill {
        left: &left_widths,
        center: &center_widths,
        right: &right_widths,
        fixed_left: rules.lead_room(),
        fixed_right: 0.0,
        capacity,
        rules: ChipRules {
            force_chip: rules.shows_more && !more.is_empty(),
            ..ChipRules::new(rules.gap, rules.chip_room())
        },
    };
    let fit = pill.fit();
    let mut split = |zone: Vec<usize>, away: &[bool]| -> Vec<usize> {
        let (gone, kept): (Vec<_>, Vec<_>) =
            zone.into_iter().zip(away).partition(|(_, away)| **away);
        more.extend(gone.into_iter().map(|(index, _)| index));
        kept.into_iter().map(|(index, _)| index).collect()
    };
    let (left, center, right) = (
        split(left, &fit.left),
        split(center, &fit.center),
        split(right, &fit.right),
    );
    if !rules.shows_more {
        more.clear();
    }
    let total = |zone: &[usize]| {
        let widths = zone.iter().map(|index| items[*index].width.ceil());
        widths.sum::<f64>() + rules.gap * zone.len().saturating_sub(1) as f64
    };
    let chip = if more.is_empty() { 0.0 } else { rules.chip };
    let join = |a: f64, b: f64| {
        if a > 0.0 && b > 0.0 {
            a + rules.gap + b
        } else {
            a + b
        }
    };
    let (left_side, right_side) = (
        join(rules.lead.ceil(), total(&left)),
        join(total(&right), chip),
    );
    let middle = total(&center);
    let content = if middle > 0.0 {
        let side = left_side.max(right_side);
        join(middle, side) + if side > 0.0 { side + rules.gap } else { 0.0 }
    } else {
        join(left_side, right_side)
    };
    let width = rules.fixed.unwrap_or_else(|| {
        bare_width(content + 2.0 * rules.padding, rules.width_extra).min(rules.cap)
    });
    Plan {
        left,
        center,
        right,
        more,
        width,
        ..Plan::default()
    }
}
