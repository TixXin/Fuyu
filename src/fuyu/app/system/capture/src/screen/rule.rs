use std::time::Duration;

pub const POLL: Duration = Duration::from_millis(400);
pub const RESTING_POLL: Duration = Duration::from_secs(1);
pub const RESTING_AFTER: Duration = Duration::from_secs(20);
pub const RETRY: Duration = Duration::from_secs(60);

pub fn next_read(available: bool, unchanged_for: Duration) -> Duration {
    if !available {
        RETRY
    } else if unchanged_for >= RESTING_AFTER {
        RESTING_POLL
    } else {
        POLL
    }
}

#[cfg(any(windows, test))]
pub fn percent_of_range(low: u32, current: u32, high: u32) -> u32 {
    let span = high - low;
    ((current.clamp(low, high) - low) * 100 + span / 2) / span
}

#[cfg(any(windows, test))]
pub fn value_in_range(low: u32, percent: u32, high: u32) -> u32 {
    low + ((high - low) * percent.min(100) + 50) / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_slows_down_while_nothing_changes() {
        assert_eq!(next_read(true, Duration::from_secs(1)), POLL);
        assert_eq!(next_read(true, RESTING_AFTER), RESTING_POLL);
        assert_eq!(next_read(false, Duration::ZERO), RETRY);
    }

    #[test]
    fn a_monitor_range_maps_to_percent_and_back() {
        assert_eq!(percent_of_range(0, 50, 100), 50);
        assert_eq!(percent_of_range(20, 20, 120), 0);
        assert_eq!(percent_of_range(20, 70, 120), 50);
        assert_eq!(percent_of_range(0, 300, 200), 100);
        assert_eq!(value_in_range(20, 50, 120), 70);
        assert_eq!(value_in_range(0, 250, 80), 80);
    }
}
