#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChipRules {
    pub gap: f64,
    pub chip: f64,
    pub auto: bool,
    pub force_chip: bool,
}

impl ChipRules {
    pub fn new(gap: f64, chip: f64) -> Self {
        Self {
            gap,
            chip,
            auto: true,
            force_chip: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PillFit {
    pub away: Vec<bool>,
    pub chip: bool,
    pub used: f64,
}

pub fn fit_pill(widths: &[f64], capacity: f64, rules: ChipRules) -> PillFit {
    let pack = |room: f64| {
        let mut used = 0.0;
        let away: Vec<bool> = widths
            .iter()
            .map(|width| {
                if *width <= 0.0 {
                    return false;
                }
                if rules.auto && used + width + rules.gap > room {
                    return true;
                }
                used += width + rules.gap;
                false
            })
            .collect();
        (away, used)
    };
    let (away, used) = pack(capacity);
    if !away.contains(&true) && !rules.force_chip {
        return PillFit {
            away,
            chip: false,
            used,
        };
    }
    let chip = rules.chip + rules.gap;
    let (away, used) = if rules.auto && used + chip > capacity {
        pack(capacity - chip)
    } else {
        (away, used)
    };
    PillFit {
        away,
        chip: true,
        used: used + chip,
    }
}

pub fn widest_inner_width(inner: f64, outer: f64, cap: f64) -> f64 {
    inner + (cap - outer).max(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriPill<'a> {
    pub left: &'a [f64],
    pub center: &'a [f64],
    pub right: &'a [f64],
    pub fixed_left: f64,
    pub fixed_right: f64,
    pub capacity: f64,
    pub rules: ChipRules,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriPillFit {
    pub left: Vec<bool>,
    pub center: Vec<bool>,
    pub right: Vec<bool>,
    pub chip: bool,
}

fn span(widths: &[f64], away: &[bool], gap: f64) -> f64 {
    let shown: Vec<f64> = widths
        .iter()
        .zip(away)
        .filter(|(width, away)| **width > 0.0 && !**away)
        .map(|(width, _)| *width)
        .collect();
    shown.iter().sum::<f64>() + gap * shown.len().saturating_sub(1) as f64
}

fn drop_last(widths: &[f64], away: &mut [bool]) -> bool {
    let last = (0..widths.len())
        .rev()
        .find(|index| !away[*index] && widths[*index] > 0.0);
    if let Some(index) = last {
        away[index] = true;
    }
    last.is_some()
}

impl TriPill<'_> {
    fn sides(&self, away: &TriPillFit) -> (f64, f64) {
        let gap = self.rules.gap;
        let spaced = |used: f64| if used > 0.0 { used + gap } else { 0.0 };
        let right = span(self.right, &away.right, gap);
        let chip = if !away.chip {
            0.0
        } else if right > 0.0 || self.fixed_right > 0.0 {
            self.rules.chip + gap
        } else {
            self.rules.chip
        };
        (
            self.fixed_left + spaced(span(self.left, &away.left, gap)),
            self.fixed_right + right + chip + if right > 0.0 || away.chip { gap } else { 0.0 },
        )
    }

    fn need(&self, away: &TriPillFit) -> f64 {
        let (left, right) = self.sides(away);
        let center = span(self.center, &away.center, self.rules.gap);
        if center > 0.0 {
            center + 2.0 * left.max(right)
        } else {
            left + right
        }
    }

    fn solve(&self, chip: bool) -> TriPillFit {
        let mut away = TriPillFit {
            left: vec![false; self.left.len()],
            center: vec![false; self.center.len()],
            right: vec![false; self.right.len()],
            chip,
        };
        while self.rules.auto && self.need(&away) > self.capacity + 1.0 {
            let (left, right) = self.sides(&away);
            let left_first = left > right && drop_last(self.left, &mut away.left);
            let dropped = left_first
                || drop_last(self.right, &mut away.right)
                || drop_last(self.left, &mut away.left)
                || drop_last(self.center, &mut away.center);
            if !dropped {
                break;
            }
        }
        away
    }

    pub fn fit(&self) -> TriPillFit {
        let first = self.solve(self.rules.force_chip);
        let spilled = [&first.left, &first.center, &first.right]
            .iter()
            .any(|away| away.contains(&true));
        if spilled && !first.chip {
            self.solve(true)
        } else {
            first
        }
    }
}
