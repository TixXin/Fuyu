use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Limits {
    pub start: Duration,
    pub wait_for_start: Duration,
    pub stop: Duration,
    pub idle: Duration,
    pub unopened: Duration,
    pub call: Duration,
    pub ask: Duration,
    pub update_wait: Duration,
    pub fault_window: Duration,
    pub faults: usize,
    pub depth: usize,
    pub in_flight: usize,
    pub watches: usize,
    pub events_for: Duration,
    pub events: usize,
    pub event_bytes: usize,
    pub states: usize,
    pub state_bytes: usize,
    pub queued: usize,
    pub often: u32,
    pub often_for: Duration,
    pub slow_gap: Duration,
    pub save_after: Duration,
    pub snapshots: usize,
    pub snapshots_for: Duration,
    pub suspect_for: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(10),
            wait_for_start: Duration::from_secs(5),
            stop: Duration::from_secs(2),
            idle: Duration::from_secs(600),
            unopened: Duration::from_secs(15),
            call: Duration::from_secs(30),
            ask: Duration::from_secs(10),
            update_wait: Duration::from_secs(10),
            fault_window: Duration::from_secs(600),
            faults: 3,
            depth: 16,
            in_flight: 64,
            watches: 256,
            events_for: Duration::from_secs(600),
            events: 1000,
            event_bytes: 8 << 20,
            states: 64,
            state_bytes: 16 << 20,
            queued: 10_000,
            often: 10,
            often_for: Duration::from_secs(300),
            slow_gap: Duration::from_secs(1),
            save_after: Duration::from_secs(2),
            snapshots: 3,
            snapshots_for: Duration::from_secs(14 * 24 * 3600),
            suspect_for: Duration::from_secs(3 * 24 * 3600),
        }
    }
}
