use crate::{
    bar::{
        center::{COEXIST_MIN_BAR_WIDTH, CenterRules, Zones, place_center},
        items::Placement,
        lanes::{LEAST_PER_WING, Pair, Side, Wing, WingItem, auto_wing, fit_wings},
        pill::ChipRules,
        plan::{Measured, Plan, PlanRules, plan, zones},
        room::{AUTO_WING_MAX, MIN_TEXT_WIDTH},
        width::text_width,
    },
    place::MIN_NOTCH_WING,
};

pub const FLOOR: f64 = 160.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSize<'a> {
    pub measure: &'a str,
    pub natural: f64,
}

fn spaced(width: f64, gap: f64) -> f64 {
    if width > 0.0 { width + gap } else { 0.0 }
}

pub fn plan_beside(
    items: &[Measured],
    saved: &[Placement],
    rules: PlanRules,
    line: LineSize,
) -> Plan {
    let floor = line.natural.clamp(0.0, FLOOR).ceil();
    let kept = floor + rules.gap;
    let made = plan(
        items,
        saved,
        PlanRules {
            cap: rules.cap - kept,
            fixed: rules.fixed.map(|width| width - kept),
            ..rules
        },
    );
    let total = |zone: &[usize]| {
        let widths = zone.iter().map(|index| items[*index].width.ceil());
        widths.sum::<f64>() + rules.gap * zone.len().saturating_sub(1) as f64
    };
    let chip = if made.more.is_empty() {
        0.0
    } else {
        rules.chip
    };
    let (left, center) = (
        rules.lead_room() + spaced(total(&made.left), rules.gap),
        spaced(total(&made.center), rules.gap),
    );
    let right = spaced(total(&made.right), rules.gap) + spaced(chip, rules.gap);
    let width = rules.fixed.unwrap_or_else(|| {
        (text_width(line.measure, 0.0, rules.width_extra) + left + center + right)
            .max(left + center + right + floor + 2.0 * rules.padding)
            .min(rules.cap)
    });
    let wing = (width - center - rules.gap) / 2.0 - rules.padding;
    let fits = width >= COEXIST_MIN_BAR_WIDTH && wing >= left + floor && wing >= right - rules.gap;
    let placed = place_center(
        CenterRules {
            has_main_line: true,
            coexist_fits: fits,
            ..CenterRules::default()
        },
        Zones {
            left: made.left,
            center: made.center,
            right: made.right,
        },
    );
    let room = if placed.coexist {
        wing - left
    } else {
        width - 2.0 * rules.padding - left - center - right
    };
    Plan {
        left: placed.zones.left,
        center: placed.zones.center,
        right: placed.zones.right,
        width,
        line: room.max(0.0),
        ..made
    }
}

pub fn plan_around(
    items: &[Measured],
    saved: &[Placement],
    rules: PlanRules,
    (notch, widest_wing): (f64, f64),
    line: Option<LineSize>,
) -> Plan {
    let (
        Zones {
            left,
            center,
            right,
        },
        mut more,
    ) = zones(items, saved);
    let right: Vec<usize> = center.into_iter().chain(right).collect();
    let chips = ChipRules {
        force_chip: rules.shows_more && !more.is_empty(),
        ..ChipRules::new(rules.gap, rules.chip_room())
    };
    let wings = |capacity: f64| {
        let wing = |zone: &[usize]| Wing {
            items: zone
                .iter()
                .map(|index| {
                    let item = &items[*index];
                    let width = item.width.ceil();
                    if saved.iter().any(|place| place.id == item.offered.id) {
                        WingItem::fixed(width)
                    } else {
                        WingItem::movable(width)
                    }
                })
                .collect(),
            capacity,
        };
        Pair::new(wing(&left), wing(&right))
    };
    let reserved = rules.padding + rules.gap;
    let set = line.map_or(MIN_NOTCH_WING, |line| {
        let wider = text_width(line.measure, 0.0, rules.width_extra) - MIN_TEXT_WIDTH;
        (MIN_NOTCH_WING + wider).clamp(MIN_NOTCH_WING, AUTO_WING_MAX)
    });
    let wing = auto_wing(&wings(0.0), Pair::new(reserved, reserved), chips, set)
        .min(widest_wing)
        .max(0.0);
    let fit = fit_wings(&wings(wing - reserved), chips, LEAST_PER_WING);
    let (mut on_left, mut on_right) = (Vec::new(), Vec::new());
    for (at, index) in left.iter().enumerate() {
        match (fit.away.left[at], fit.moved.left[at]) {
            (true, _) => more.push(*index),
            (false, false) => on_left.push(*index),
            (false, true) => on_right.push(*index),
        }
    }
    for (at, index) in right.iter().enumerate() {
        match (fit.away.right[at], fit.moved.right[at]) {
            (true, _) => more.push(*index),
            (false, false) => on_right.push(*index),
            (false, true) => on_left.push(*index),
        }
    }
    if !rules.shows_more {
        more.clear();
    }
    Plan {
        left: on_left,
        right: on_right,
        chip_on_left: fit.chip == Some(Side::Left) && !more.is_empty(),
        more,
        width: notch + 2.0 * wing,
        ..Plan::default()
    }
}
