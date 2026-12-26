use std::sync::atomic::{AtomicI32, AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg_attr(windows, path = "clock/win.rs")]
#[cfg_attr(not(windows), path = "clock/mac.rs")]
mod os;

pub trait Clock: Send + Sync {
    fn wall_ms(&self) -> i64;
    fn steady_ms(&self) -> i64;
    fn utc_offset_minutes(&self) -> i32;
}

pub fn wall_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn wall_ms(&self) -> i64 {
        wall_ms()
    }

    fn steady_ms(&self) -> i64 {
        i64::try_from(os::including_sleep().as_millis()).unwrap_or(i64::MAX)
    }

    fn utc_offset_minutes(&self) -> i32 {
        os::utc_offset_minutes()
    }
}

pub fn awake() -> std::time::Duration {
    os::awake()
}

#[derive(Default)]
pub struct ManualClock {
    wall: AtomicI64,
    steady: AtomicI64,
    offset: AtomicI32,
}

impl ManualClock {
    pub fn starting_at(wall_ms: i64) -> Self {
        Self {
            wall: AtomicI64::new(wall_ms),
            ..Self::default()
        }
    }

    pub fn pass(&self, ms: i64) {
        self.wall.fetch_add(ms, Ordering::SeqCst);
        self.steady.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn set_wall(&self, wall_ms: i64) {
        self.wall.store(wall_ms, Ordering::SeqCst);
    }

    pub fn set_offset(&self, minutes: i32) {
        self.offset.store(minutes, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn wall_ms(&self) -> i64 {
        self.wall.load(Ordering::SeqCst)
    }

    fn steady_ms(&self) -> i64 {
        self.steady.load(Ordering::SeqCst)
    }

    fn utc_offset_minutes(&self) -> i32 {
        self.offset.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_clock_moves_forward_and_knows_a_plausible_offset() {
        let clock = SystemClock;
        let (first, woke) = (clock.steady_ms(), awake());
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(clock.steady_ms() - first >= 20);
        assert!(awake() >= woke);
        assert!((-14 * 60..=14 * 60).contains(&clock.utc_offset_minutes()));
        assert!(clock.wall_ms() > 1_700_000_000_000);
    }
}
