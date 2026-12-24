use crate::pages::layout::Step;

pub const ZONE: f64 = 36.0;
pub const DWELL_MS: f64 = 450.0;
pub const REPEAT_MS: f64 = 800.0;
const FLICK: f64 = 1.1;
const TRAIL_MS: f64 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub x: f64,
    pub width: f64,
    pub inside: bool,
    pub back: bool,
    pub forward: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeFlip {
    zone: Option<Step>,
    can: bool,
    since: f64,
    need: f64,
    trail: Vec<(f64, f64)>,
}

impl EdgeFlip {
    pub fn feed(&mut self, seen: Seen, now: f64) -> Option<Step> {
        self.trail.push((seen.x, now));
        while self.trail.len() > 2 && now - self.trail[0].1 > TRAIL_MS {
            self.trail.remove(0);
        }
        let zone = if !seen.inside {
            None
        } else if seen.x < ZONE {
            Some(Step::Back)
        } else if seen.x > seen.width - ZONE {
            Some(Step::Forward)
        } else {
            None
        };
        if zone != self.zone {
            let (first, since) = self.trail[0];
            let speed = (seen.x - first) / (now - since).max(1.0);
            let is_flick = match zone {
                Some(Step::Back) => -speed > FLICK,
                Some(Step::Forward) => speed > FLICK,
                None => false,
            };
            self.zone = zone;
            self.since = now;
            self.need = if is_flick { 0.0 } else { DWELL_MS };
        }
        let step = zone?;
        self.can = match step {
            Step::Back => seen.back,
            Step::Forward => seen.forward,
        };
        if !self.can {
            self.since = now;
            return None;
        }
        if now - self.since < self.need {
            return None;
        }
        self.since = now;
        self.need = REPEAT_MS;
        Some(step)
    }

    pub fn zone(&self) -> Option<Step> {
        self.zone.filter(|_| self.can)
    }

    pub fn wait(&self, now: f64) -> Option<f64> {
        self.zone().map(|_| (self.since + self.need - now).max(0.0))
    }
}
