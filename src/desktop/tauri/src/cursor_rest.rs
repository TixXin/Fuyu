use std::time::{Duration, Instant};

const RESTING_AFTER: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(crate) struct CursorRest {
    last: Option<(f64, f64)>,
    still_since: Option<Instant>,
}

impl CursorRest {
    pub(crate) fn observe(&mut self, cursor: Option<(f64, f64)>) -> bool {
        self.observe_at(cursor, Instant::now())
    }

    fn observe_at(&mut self, cursor: Option<(f64, f64)>, now: Instant) -> bool {
        if cursor.is_none() || cursor != self.last {
            self.last = cursor;
            self.still_since = Some(now);
            return false;
        }
        let since = *self.still_since.get_or_insert(now);
        now.saturating_duration_since(since) >= RESTING_AFTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_rests_after_a_second_without_moving() {
        let start = Instant::now();
        let mut rest = CursorRest::default();
        assert!(!rest.observe_at(Some((1.0, 2.0)), start));
        assert!(!rest.observe_at(Some((1.0, 2.0)), start + Duration::from_millis(900)));
        assert!(rest.observe_at(Some((1.0, 2.0)), start + Duration::from_millis(1100)));
        assert!(!rest.observe_at(Some((5.0, 2.0)), start + Duration::from_millis(1200)));
        assert!(!rest.observe_at(None, start + Duration::from_secs(5)));
    }
}
