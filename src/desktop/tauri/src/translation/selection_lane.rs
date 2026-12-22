use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Lane {
    is_taken: AtomicBool,
}

pub(super) struct Turn<'a>(&'a Lane);

impl Lane {
    pub(super) const fn new() -> Self {
        Self { is_taken: AtomicBool::new(false) }
    }

    pub(super) fn claim(&self) -> Option<Turn<'_>> {
        (!self.is_taken.swap(true, Ordering::AcqRel)).then(|| Turn(self))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.is_taken.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::Lane;

    #[test]
    fn a_second_request_is_turned_away_instead_of_waiting_for_the_first() {
        let lane = Lane::new();
        let first = lane.claim();
        assert!(first.is_some());
        assert!(lane.claim().is_none());
        drop(first);
        assert!(lane.claim().is_some());
    }
}
