use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

pub const CAPS_LOCK_EVENT: &str = "caps-lock-changed";
pub const NUM_LOCK_EVENT: &str = "num-lock-changed";
pub const PASSWORD_FIELD_EVENT: &str = "caps-lock-password-field-changed";

const POLL: Duration = Duration::from_millis(150);
const ASLEEP_AFTER: Duration = Duration::from_secs(2);
const PASSWORD_POLL_STRIDE: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeSource {
    Key,
    Wake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct CapsLockChange {
    pub on: bool,
    pub source: ChangeSource,
}

#[derive(Debug, Default)]
pub struct CapsLockTracker {
    last: Option<bool>,
}

impl CapsLockTracker {
    pub fn update(&mut self, on: bool, since_last_read: Duration) -> Option<CapsLockChange> {
        let previous = self.last.replace(on)?;
        if previous == on {
            return None;
        }
        let source = if since_last_read >= ASLEEP_AFTER { ChangeSource::Wake } else { ChangeSource::Key };
        Some(CapsLockChange { on, source })
    }
}

#[derive(Debug, Default)]
pub struct PasswordFieldTracker {
    focused: bool,
    tick: u8,
}

impl PasswordFieldTracker {
    pub fn update(&mut self, caps_on: bool, read_focused: impl FnOnce() -> bool) -> Option<bool> {
        if !caps_on {
            self.tick = 0;
            if self.focused {
                self.focused = false;
                return Some(false);
            }
            return None;
        }
        let should_poll = self.tick == 0;
        self.tick = (self.tick + 1) % PASSWORD_POLL_STRIDE;
        if !should_poll {
            return None;
        }
        let next = read_focused();
        if next != self.focused {
            self.focused = next;
            return Some(next);
        }
        None
    }
}

pub struct Readers<C, N, P> {
    pub caps_lock_on: C,
    pub num_lock_on: N,
    pub other_app_password_field_focused: P,
}

pub fn watch<C, N, P>(readers: Readers<C, N, P>, mut emit: impl FnMut(&'static str, Value), wait: impl Fn(Duration) -> bool)
where
    C: Fn() -> bool,
    N: Fn() -> bool,
    P: Fn() -> bool,
{
    let mut caps_tracker = CapsLockTracker::default();
    let mut num_tracker = CapsLockTracker::default();
    let mut password_tracker = PasswordFieldTracker::default();
    let mut read_at = Instant::now();
    loop {
        let since_last_read = read_at.elapsed();
        read_at = Instant::now();
        let caps_on = (readers.caps_lock_on)();
        if let Some(change) = caps_tracker.update(caps_on, since_last_read) {
            emit(CAPS_LOCK_EVENT, change_value(change));
        }
        if let Some(change) = num_tracker.update((readers.num_lock_on)(), since_last_read) {
            emit(NUM_LOCK_EVENT, change_value(change));
        }
        if let Some(focused) = password_tracker.update(caps_on, &readers.other_app_password_field_focused) {
            emit(PASSWORD_FIELD_EVENT, json!(focused));
        }
        if wait(POLL) {
            return;
        }
    }
}

fn change_value(change: CapsLockChange) -> Value {
    json!({ "on": change.on, "source": change.source })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{CapsLockChange, CapsLockTracker, ChangeSource};

    const TICK: Duration = Duration::from_millis(150);

    #[test]
    fn the_first_reading_only_remembers_the_state() {
        let mut tracker = CapsLockTracker::default();
        assert_eq!(tracker.update(true, TICK), None);
        assert_eq!(tracker.update(true, TICK), None);
    }

    #[test]
    fn a_change_between_two_close_readings_comes_from_the_key() {
        let mut tracker = CapsLockTracker::default();
        tracker.update(false, TICK);
        assert_eq!(tracker.update(true, TICK), Some(CapsLockChange { on: true, source: ChangeSource::Key }));
        assert_eq!(tracker.update(false, TICK), Some(CapsLockChange { on: false, source: ChangeSource::Key }));
    }

    #[test]
    fn a_change_after_a_long_gap_happened_while_asleep() {
        let mut tracker = CapsLockTracker::default();
        tracker.update(false, TICK);
        assert_eq!(tracker.update(true, Duration::from_secs(30)), Some(CapsLockChange { on: true, source: ChangeSource::Wake }));
    }

    #[test]
    fn the_change_is_sent_as_on_and_source() {
        let change = CapsLockChange { on: true, source: ChangeSource::Wake };
        assert_eq!(serde_json::to_value(change).unwrap(), serde_json::json!({ "on": true, "source": "wake" }));
    }

    #[test]
    fn password_field_tracker_polls_only_while_caps_lock_is_on_and_clears_immediately() {
        let mut tracker = super::PasswordFieldTracker::default();
        let mut polls = 0;
        assert_eq!(tracker.update(false, || { polls += 1; true }), None);
        assert_eq!(polls, 0);
        assert_eq!(tracker.update(true, || { polls += 1; true }), Some(true));
        assert_eq!(polls, 1);
        assert_eq!(tracker.update(true, || { polls += 1; false }), None);
        assert_eq!(polls, 1);
        assert_eq!(tracker.update(true, || { polls += 1; true }), None);
        assert_eq!(polls, 2);
        assert_eq!(tracker.update(false, || { polls += 1; true }), Some(false));
        assert_eq!(polls, 2);
    }
}
