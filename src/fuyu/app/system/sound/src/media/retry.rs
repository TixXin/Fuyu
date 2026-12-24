use std::time::{Duration, Instant};

use super::Pace;

pub(super) struct Retry {
    first: Duration,
    longest: Duration,
    stable: Duration,
    failures: u32,
    connected: Option<Instant>,
    at: Option<Instant>,
}

impl Retry {
    pub(super) fn new(pace: &Pace) -> Self {
        Self {
            first: pace.first_retry,
            longest: pace.longest_retry,
            stable: pace.stable,
            failures: 0,
            connected: None,
            at: None,
        }
    }

    pub(super) fn ready(&self, now: Instant) -> bool {
        self.at.is_none_or(|at| now >= at)
    }

    pub(super) fn at(&self) -> Option<Instant> {
        self.at
    }

    pub(super) fn connected(&mut self, now: Instant) {
        self.connected = Some(now);
        self.at = None;
    }

    pub(super) fn failed(&mut self, now: Instant) -> Duration {
        let lasted = self
            .connected
            .take()
            .map(|since| now.saturating_duration_since(since));
        if lasted.is_some_and(|lasted| lasted >= self.stable) {
            self.failures = 0;
        }
        let factor = 1u32 << self.failures.min(30);
        let delay = self
            .first
            .checked_mul(factor)
            .map_or(self.longest, |delay| delay.min(self.longest));
        self.failures = self.failures.saturating_add(1);
        self.at = Some(now + delay);
        delay
    }
}
