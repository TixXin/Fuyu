use super::layout::Step;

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
        self.update(dx, 0.0, now, false);
        self.fired.is_some()
    }

    pub fn feed(&mut self, dx: f64, dy: f64, now: f64) -> Option<Step> {
        self.update(dx, dy, now, true)
    }

    fn update(&mut self, dx: f64, dy: f64, now: f64, can_turn: bool) -> Option<Step> {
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
