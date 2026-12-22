use std::time::Duration;

use crate::platform::clocks;

const SLEEP_MARGIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moment {
    pub real: Duration,
    pub awake: Duration,
}

impl Moment {
    pub fn real_since(self, earlier: Self) -> Duration {
        self.real.saturating_sub(earlier.real)
    }

    pub fn awake_since(self, earlier: Self) -> Duration {
        self.awake.saturating_sub(earlier.awake)
    }

    pub fn slept_since(self, earlier: Self) -> bool {
        self.real_since(earlier).saturating_sub(self.awake_since(earlier)) >= SLEEP_MARGIN
    }
}

pub trait Clock: Send + Sync {
    fn now(&self) -> Moment;
    fn pause(&self, length: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Moment {
        Moment { real: clocks::including_sleep(), awake: clocks::awake() }
    }

    fn pause(&self, length: Duration) {
        std::thread::sleep(length);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Clock, Moment, SystemClock};

    #[test]
    fn sleep_is_the_time_only_the_real_clock_saw() {
        let at = |real, awake| Moment { real: Duration::from_millis(real), awake: Duration::from_millis(awake) };
        assert!(at(8_000, 1_000).slept_since(at(0, 0)));
        assert!(!at(90_000, 90_000).slept_since(at(0, 0)));
        assert!(!at(90_020, 90_000).slept_since(at(0, 0)));
    }

    #[test]
    fn both_system_clocks_run_while_the_computer_is_awake() {
        let started = SystemClock.now();
        SystemClock.pause(Duration::from_millis(60));
        let now = SystemClock.now();
        assert!(now.real_since(started) >= Duration::from_millis(40), "{now:?} after {started:?}");
        assert!(now.awake_since(started) >= Duration::from_millis(40), "{now:?} after {started:?}");
        assert!(!now.slept_since(started));
    }
}
