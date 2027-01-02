use serde::{Deserialize, Serialize};

use super::{keys::Held, layout::Step};

pub const LINE_PX: f64 = 40.0;
pub const SETTLE_MS: f64 = 450.0;
pub const EXTEND_MS: f64 = 150.0;
pub const IDLE_MS: f64 = 200.0;
const THRESHOLD_PX: f64 = 50.0;
const NOTCH_PX: f64 = 100.0;
const NOTCH_SETTLE_MS: f64 = 200.0;
const NOTCH_GAP_MS: f64 = 50.0;
const NOTCH_LINE_PX: f64 = NOTCH_PX / 3.0;
const EPSILON: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TouchPhase {
    Started,
    #[default]
    Moved,
    Ended,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    Pixels { x: f64, y: f64 },
    Lines { x: f64, y: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WheelModifier {
    #[default]
    Off,
    Alt,
    Ctrl,
    Shift,
}

impl WheelModifier {
    pub fn matches(self, held: Held) -> bool {
        let only = |alt, ctrl, shift| {
            held.alt == alt && (held.ctrl || held.win) == ctrl && held.shift == shift
        };
        match self {
            Self::Off => false,
            Self::Alt => only(true, false, false),
            Self::Ctrl => only(false, true, false),
            Self::Shift => only(false, false, true),
        }
    }
}

impl Scroll {
    pub fn pixels(self) -> f64 {
        let main = |x: f64, y: f64| if y.abs() >= x.abs() { y } else { x };
        match self {
            Self::Pixels { x, y } => main(x, y),
            Self::Lines { x, y } => main(x, y) * LINE_PX,
        }
    }

    pub fn is_down_or_up(self) -> bool {
        match self {
            Self::Pixels { x, y } | Self::Lines { x, y } => y.abs() > x.abs(),
        }
    }

    fn is_notch(self, scale: f64) -> bool {
        let size = self.pixels().abs();
        if size < THRESHOLD_PX {
            return false;
        }
        if matches!(self, Self::Lines { .. }) {
            return near_multiple(size, LINE_PX);
        }
        if size >= NOTCH_PX - EPSILON && near_multiple(size, 1.0) {
            return true;
        }
        if near_multiple(size, NOTCH_LINE_PX) {
            return true;
        }
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let physical = size * scale;
        scale != 1.0
            && physical >= 2.0 * NOTCH_LINE_PX - EPSILON
            && (near_multiple(physical, NOTCH_LINE_PX) || near_multiple(physical, LINE_PX))
    }
}

fn near_multiple(value: f64, step: f64) -> bool {
    let nearest = (value / step).round() * step;
    nearest > 0.0 && (value - nearest).abs() <= EPSILON
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Settle {
    step: Step,
    since: f64,
    until: f64,
    notch: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    total: f64,
    last: Option<(f64, Step)>,
    settle: Option<Settle>,
    phase_at: Option<f64>,
}

impl Wheel {
    pub fn discard_pending(&mut self, now: f64) {
        if self.settle.is_none_or(|settle| now >= settle.until) {
            *self = Self::default();
        }
    }

    pub fn track_inertia(&mut self, scroll: Scroll, scale: f64, now: f64) -> bool {
        self.track_inertia_phase(scroll, TouchPhase::Moved, scale, now)
    }

    pub fn track_inertia_phase(
        &mut self,
        scroll: Scroll,
        phase: TouchPhase,
        scale: f64,
        now: f64,
    ) -> bool {
        self.update_phase(scroll, phase, scale, now, false);
        self.settle.is_some_and(|settle| now < settle.until)
    }

    pub fn feed(&mut self, scroll: Scroll, scale: f64, now: f64) -> Option<Step> {
        self.feed_phase(scroll, TouchPhase::Moved, scale, now)
    }

    pub fn feed_phase(
        &mut self,
        scroll: Scroll,
        phase: TouchPhase,
        scale: f64,
        now: f64,
    ) -> Option<Step> {
        self.update_phase(scroll, phase, scale, now, true)
    }

    fn update_phase(
        &mut self,
        scroll: Scroll,
        phase: TouchPhase,
        scale: f64,
        now: f64,
        can_turn: bool,
    ) -> Option<Step> {
        match phase {
            TouchPhase::Started => {
                if !can_turn {
                    *self = Self::default();
                    return None;
                }
                *self = Self {
                    phase_at: Some(now),
                    ..Self::default()
                };
                if scroll.pixels() == 0.0 {
                    return None;
                }
            }
            TouchPhase::Cancelled => {
                if let Some(settle) = self.settle.as_mut() {
                    self.phase_at = Some(now);
                    settle.until = settle.until.max(now + SETTLE_MS);
                } else {
                    *self = Self::default();
                }
                return None;
            }
            TouchPhase::Ended => {
                if self.phase_at.is_none() && self.settle.is_none() && self.total == 0.0 {
                    return None;
                }
                self.phase_at = Some(now);
                if let Some(settle) = self.settle.as_mut() {
                    settle.until = settle.until.max(now + SETTLE_MS);
                }
                if scroll.pixels() == 0.0 {
                    return None;
                }
            }
            TouchPhase::Moved => {
                if let Some(at) = self.phase_at
                    && now - at > SETTLE_MS
                {
                    *self = Self::default();
                }
            }
        }
        let delta = scroll.pixels();
        if !delta.is_finite() || delta == 0.0 {
            return None;
        }
        if self.phase_at.is_some() {
            self.phase_at = Some(now);
            if let Some(settle) = self.settle.as_mut() {
                settle.notch = false;
                settle.until = settle.until.max(now + SETTLE_MS);
                self.total = 0.0;
                return None;
            }
            if !can_turn {
                *self = Self::default();
                return None;
            }
            let direction = if delta > 0.0 {
                Step::Forward
            } else {
                Step::Back
            };
            if self.total * delta < 0.0 {
                self.total = 0.0;
            }
            self.last = Some((now, direction));
            self.total += delta;
            if self.total.abs() < THRESHOLD_PX {
                return None;
            }
            self.total = 0.0;
            self.settle = Some(Settle {
                step: direction,
                since: now,
                until: now + SETTLE_MS,
                notch: false,
            });
            return Some(direction);
        }
        let direction = if delta > 0.0 {
            Step::Forward
        } else {
            Step::Back
        };
        let notch = scroll.is_notch(scale);
        let rapid = self
            .last
            .is_some_and(|(at, before)| before == direction && now - at < NOTCH_GAP_MS);
        if let Some(settle) = self.settle.as_mut().filter(|settle| now < settle.until) {
            if settle.step == direction {
                if !settle.notch {
                    settle.until = settle.until.max(now + EXTEND_MS);
                } else if !notch || rapid {
                    settle.notch = false;
                    settle.until = (settle.since + SETTLE_MS).max(now + EXTEND_MS);
                }
                self.total = 0.0;
                self.last = Some((now, direction));
                return None;
            }
            self.settle = None;
            self.total = 0.0;
        }
        if !can_turn {
            *self = Self::default();
            return None;
        }
        let idle = self.last.is_none_or(|(at, _)| now - at > IDLE_MS);
        if idle || self.total * delta < 0.0 {
            self.total = 0.0;
        }
        let single = self.total == 0.0 && notch && !rapid;
        self.last = Some((now, direction));
        self.total += delta;
        if self.total.abs() < THRESHOLD_PX {
            return None;
        }
        self.total = 0.0;
        self.settle = Some(Settle {
            step: direction,
            since: now,
            until: now + if single { NOTCH_SETTLE_MS } else { SETTLE_MS },
            notch: single,
        });
        Some(direction)
    }

    pub fn turn<'a>(
        &mut self,
        scroll: Scroll,
        scale: f64,
        now: f64,
        pages: &[&'a str],
        current: &str,
    ) -> Option<&'a str> {
        if pages.len() <= 1 {
            return None;
        }
        let step = self.feed(scroll, scale, now)?;
        let index = pages.iter().position(|page| *page == current)?;
        Some(pages[step.wrap(index, pages.len())])
    }
}
