use std::collections::BTreeMap;

pub const FIT_STEP: f64 = 8.0;
pub const FIT_SHRINK: f64 = 32.0;
pub const FIT_GAP: f64 = 8.0;
pub const FIRST_PAINT_GRACE_MS: u64 = 350;

pub fn hold_width(held: Option<f64>, measured: f64, floor: f64) -> f64 {
    let next = ((measured.max(0.0) / FIT_STEP).ceil() * FIT_STEP).max(floor.max(0.0).ceil());
    match held {
        Some(held) if next <= held && next > held - FIT_SHRINK => held,
        _ => next,
    }
}

pub fn declared_floor(width: Option<f64>) -> f64 {
    width
        .filter(|width| width.is_finite() && *width > 0.0)
        .unwrap_or(0.0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeldWidths {
    widths: BTreeMap<String, f64>,
    overflow: Option<f64>,
}

impl HeldWidths {
    pub fn report(&mut self, id: &str, measured: f64, floor: f64) -> bool {
        let before = self.widths.get(id).copied();
        let next = hold_width(before, measured, floor);
        if before == Some(next) {
            return false;
        }
        self.widths.insert(id.to_owned(), next);
        true
    }

    pub fn hold_overflow(&mut self, width: Option<f64>) -> bool {
        let next = width.map(|width| hold_width(self.overflow, width, 0.0));
        let changed = next != self.overflow;
        self.overflow = next;
        changed
    }

    pub fn forget(&mut self, id: &str) -> bool {
        self.widths.remove(id).is_some()
    }

    pub fn get(&self, id: &str) -> Option<f64> {
        self.widths.get(id).copied()
    }

    pub fn total(&self) -> f64 {
        self.widths
            .values()
            .chain(self.overflow.iter())
            .map(|width| width + FIT_GAP)
            .sum()
    }

    pub fn overflowing(&self) -> bool {
        self.overflow.is_some()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContentParts {
    pub pad_start: f64,
    pub pad_end: f64,
    pub left: f64,
    pub right: f64,
    pub open: f64,
    pub center: f64,
}

pub fn content_need(parts: ContentParts) -> f64 {
    let left = parts.pad_start + parts.left;
    let right = parts.pad_end + parts.right;
    if parts.center > 0.0 {
        (parts.center + 2.0 * left.max(right)).ceil()
    } else {
        (left + right + parts.open).ceil()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstPaint {
    pub width: f64,
    pub retry_in: Option<u64>,
}

pub fn width_until_painted(
    measured: f64,
    previous: f64,
    painted: bool,
    mounted_at: u64,
    now: u64,
) -> FirstPaint {
    if measured > 0.0 {
        return FirstPaint {
            width: measured,
            retry_in: None,
        };
    }
    let remaining = (mounted_at + FIRST_PAINT_GRACE_MS).saturating_sub(now);
    if painted || previous <= 0.0 || remaining == 0 {
        return FirstPaint {
            width: 0.0,
            retry_in: None,
        };
    }
    FirstPaint {
        width: previous,
        retry_in: Some(remaining),
    }
}
