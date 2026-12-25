use tokio::time::{Duration, Instant};

use crate::limits::Limits;

const PARTS: u32 = 10;

pub(super) struct Pace {
    since: Instant,
    woken: u32,
    busy: u32,
    last: Instant,
    slow: Option<Instant>,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            woken: 0,
            busy: 0,
            last: now,
            slow: None,
        }
    }

    pub fn woken(&mut self, now: Instant, limits: &Limits) -> bool {
        self.last = now;
        let part = limits.often_for / PARTS;
        let over = now - self.since;
        if over >= part {
            let enough = f64::from(limits.often) * part.as_secs_f64();
            let busy = over < part * 2 && f64::from(self.woken) >= enough;
            self.busy = if busy { self.busy + 1 } else { 0 };
            (self.since, self.woken) = (now, 0);
        }
        self.woken += 1;
        let begins = self.busy >= PARTS && self.slow.is_none();
        if begins {
            self.busy = 0;
            self.slow = Some(now + limits.often_for);
        }
        begins
    }

    pub fn over(&mut self, now: Instant) -> bool {
        self.slow.take_if(|until| *until <= now).is_some()
    }

    pub fn until(&self) -> Option<Instant> {
        self.slow
    }

    pub fn not_before(&self, gap: Duration) -> Option<Instant> {
        self.slow.map(|_| self.last + gap)
    }
}
