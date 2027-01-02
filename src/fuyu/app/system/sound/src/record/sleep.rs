use std::time::Duration;

use app_system_base::{
    Result,
    clock::{Clock, SystemClock, awake},
    subscription::Subscription,
};

pub(crate) const SLEEP_JUMP_MS: i64 = 2_000;

pub type SleepCallback = Box<dyn Fn() + Send + Sync>;

pub trait SleepWatch: Send + Sync {
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription>;
}

impl<F> SleepWatch for F
where
    F: Fn(SleepCallback) -> Result<Subscription> + Send + Sync,
{
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription> {
        self(on_sleep)
    }
}

pub(crate) struct SleepDetector {
    baseline_gap_ms: i64,
}

impl SleepDetector {
    pub(crate) fn now() -> Self {
        Self::from_readings(SystemClock.steady_ms(), awake())
    }

    pub(crate) fn from_readings(steady_ms: i64, awake_time: Duration) -> Self {
        let awake_ms = i64::try_from(awake_time.as_millis()).unwrap_or(i64::MAX);
        Self {
            baseline_gap_ms: steady_ms.saturating_sub(awake_ms),
        }
    }

    pub(crate) fn slept(&self) -> bool {
        self.slept_at(SystemClock.steady_ms(), awake())
    }

    pub(crate) fn slept_at(&self, steady_ms: i64, awake_time: Duration) -> bool {
        let awake_ms = i64::try_from(awake_time.as_millis()).unwrap_or(i64::MAX);
        let gap = steady_ms.saturating_sub(awake_ms);
        gap.saturating_sub(self.baseline_gap_ms) >= SLEEP_JUMP_MS
    }
}
