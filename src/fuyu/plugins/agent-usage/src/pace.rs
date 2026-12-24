use serde::{Deserialize, Serialize};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pace {
    pub tried_ms: i64,
    pub next_ms: i64,
    pub hold_ms: i64,
    pub failures: u32,
}

impl Pace {
    pub fn due(&self, now: i64, manual: bool) -> bool {
        if manual {
            now - self.tried_ms >= MINUTE && now >= self.hold_ms
        } else {
            now >= self.next_ms
        }
    }

    pub fn worked(&mut self, now: i64, gap: i64) {
        *self = Self {
            tried_ms: now,
            next_ms: now + gap,
            hold_ms: 0,
            failures: 0,
        };
    }

    pub fn failed(&mut self, now: i64, wait: i64) {
        self.tried_ms = now;
        self.next_ms = now + wait;
        self.failures = self.failures.saturating_add(1);
    }

    pub fn doubled(&self, gap: i64, doublings: u32, max: i64) -> i64 {
        gap.saturating_mul(1 << self.failures.min(doublings))
            .min(max.max(gap))
    }
}
