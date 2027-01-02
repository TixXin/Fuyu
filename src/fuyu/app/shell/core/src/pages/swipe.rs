use super::{layout::Step, wheel::TouchPhase};

const DISTANCE_PX: f64 = 80.0;
pub const QUIET_MS: f64 = 300.0;
const SIDEWAYS_RATIO: f64 = 1.5;
const SETTLED_SHARE: f64 = 0.2;
const SETTLED_PX: f64 = 3.0;
const REBOUND_EVENTS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swipe {
    dx: f64,
    dy: f64,
    last: f64,
    fired: Option<Step>,
    peak: f64,
    low: f64,
    previous: f64,
    rising: u32,
    phased: bool,
    ended: bool,
}

impl Default for Swipe {
    fn default() -> Self {
        Self {
            dx: 0.0,
            dy: 0.0,
            last: f64::NEG_INFINITY,
            fired: None,
            peak: 0.0,
            low: f64::INFINITY,
            previous: 0.0,
            rising: 0,
            phased: false,
            ended: false,
        }
    }
}

fn direction(dx: f64) -> Step {
    if dx > 0.0 { Step::Forward } else { Step::Back }
}

impl Swipe {
    fn is_new(&self, dx: f64) -> bool {
        let Some(fired) = self.fired else {
            return false;
        };
        let size = dx.abs();
        if size >= SETTLED_PX && direction(dx) != fired {
            return true;
        }
        self.low <= SETTLED_PX.max(self.peak * SETTLED_SHARE)
            && self.rising + 1 >= REBOUND_EVENTS
            && size > self.previous
            && size >= self.low * 2.0 + SETTLED_PX
    }

    pub fn discard_pending(&mut self) {
        if self.fired.is_none() {
            *self = Self::default();
        }
    }

    pub fn track_inertia(&mut self, dx: f64, now: f64) -> bool {
        self.track_inertia_phase(dx, TouchPhase::Moved, now)
    }

    pub fn track_inertia_phase(&mut self, dx: f64, phase: TouchPhase, now: f64) -> bool {
        self.update_phase(dx, 0.0, phase, now, false);
        self.fired.is_some()
    }

    pub fn feed(&mut self, dx: f64, dy: f64, now: f64) -> Option<Step> {
        self.feed_phase(dx, dy, TouchPhase::Moved, now)
    }

    pub fn feed_phase(&mut self, dx: f64, dy: f64, phase: TouchPhase, now: f64) -> Option<Step> {
        self.update_phase(dx, dy, phase, now, true)
    }

    fn update_phase(
        &mut self,
        dx: f64,
        dy: f64,
        phase: TouchPhase,
        now: f64,
        can_turn: bool,
    ) -> Option<Step> {
        if !dx.is_finite() || !dy.is_finite() {
            return None;
        }
        match phase {
            TouchPhase::Started => {
                if !can_turn {
                    *self = Self::default();
                    return None;
                }
                if self.fired.is_some()
                    || self.ended
                    || self.dx != 0.0
                    || self.dy != 0.0
                    || now - self.last > QUIET_MS
                {
                    *self = Self::default();
                }
                self.phased = true;
                self.last = now;
                if dx == 0.0 && dy == 0.0 {
                    return None;
                }
            }
            TouchPhase::Cancelled => {
                if self.fired.is_some() {
                    self.phased = true;
                    self.ended = true;
                    self.last = now;
                } else {
                    *self = Self::default();
                }
                return None;
            }
            TouchPhase::Ended => {
                if !self.phased && self.fired.is_none() && self.dx == 0.0 && self.dy == 0.0 {
                    return None;
                }
                self.phased = true;
                self.ended = true;
                self.last = now;
                if dx == 0.0 && dy == 0.0 {
                    return None;
                }
            }
            TouchPhase::Moved => {
                if dx == 0.0 && dy == 0.0 {
                    return None;
                }
                if self.phased && now - self.last > QUIET_MS {
                    *self = Self::default();
                }
            }
        }
        if self.phased {
            self.last = now;
            if self.fired.is_some() {
                return None;
            }
            if !can_turn {
                *self = Self::default();
                return None;
            }
            self.dx += dx;
            self.dy += dy;
            let sideways = self.dx.abs() >= self.dy.abs() * SIDEWAYS_RATIO;
            if !sideways || self.dx.abs() < DISTANCE_PX {
                return None;
            }
            self.fired = Some(direction(self.dx));
            return self.fired;
        }
        if dx == 0.0 {
            if now - self.last > QUIET_MS {
                *self = Self::default();
            }
            if self.fired.is_some() {
                self.last = now;
            } else if can_turn {
                self.last = now;
                self.dy += dy;
            }
            return None;
        }
        if now - self.last > QUIET_MS || self.is_new(dx) {
            *self = Self::default();
        }
        if !can_turn && self.fired.is_none() {
            return None;
        }
        let size = dx.abs();
        self.last = now;
        self.peak = self.peak.max(size);
        if self.fired.is_some() {
            self.low = self.low.min(size);
        }
        self.rising = if size > self.previous {
            self.rising + 1
        } else {
            0
        };
        self.previous = size;
        if self.fired.is_some() {
            return None;
        }
        self.dx += dx;
        self.dy += dy;
        let sideways = self.dx.abs() >= self.dy.abs() * SIDEWAYS_RATIO;
        if !sideways || self.dx.abs() < DISTANCE_PX {
            return None;
        }
        self.fired = Some(direction(self.dx));
        self.low = f64::INFINITY;
        self.fired
    }
}
