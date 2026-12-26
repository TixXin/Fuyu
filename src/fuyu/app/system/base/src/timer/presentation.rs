use std::sync::{
    Arc, Weak,
    atomic::{AtomicU8, Ordering},
};

use super::Inner;

const NEW: u8 = 0;
const OFFERED: u8 = 1;
const SHOWN: u8 = 2;
const RETRY: u8 = 3;

#[derive(Debug, Clone, Default)]
pub(super) struct Attempt(Arc<AtomicU8>);

impl Attempt {
    pub fn offer(&self, seq: u64, first: bool, timer: &Arc<Inner>) -> Option<Presentation> {
        let previous = self.0.fetch_update(Ordering::AcqRel, Ordering::Acquire, |state| {
            matches!(state, NEW | RETRY).then_some(OFFERED)
        }).ok()?;
        Some(Presentation {
            state: Arc::downgrade(&self.0),
            timer: Arc::downgrade(timer),
            seq,
            first: first && previous == NEW,
        })
    }

    pub fn started(&self) -> bool {
        self.0.load(Ordering::Acquire) != NEW
    }

    pub fn shown(&self) -> bool {
        self.0.load(Ordering::Acquire) == SHOWN
    }
}

pub struct Presentation {
    state: Weak<AtomicU8>,
    timer: Weak<Inner>,
    pub seq: u64,
    pub first: bool,
}

impl Presentation {
    pub fn current(&self) -> bool {
        self.state.strong_count() > 0
    }

    pub fn show(self, display: impl FnOnce() -> bool) {
        if let Some(state) = self.state.upgrade() && display() {
            state.store(SHOWN, Ordering::Release);
            if let Some(timer) = self.timer.upgrade() {
                timer.wake.notify_one();
            }
        }
    }
}

impl Drop for Presentation {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            let _ = state.compare_exchange(OFFERED, RETRY, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}
