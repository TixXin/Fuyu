use std::sync::{Arc, atomic::{AtomicU8, Ordering}};

use tokio::sync::Notify;

const OPEN: u8 = 0;
const REQUESTED: u8 = 1;
const INSTALLING: u8 = 2;
const FINISHED: u8 = 3;
const STOPPED: u8 = 4;
const UNKNOWN: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopStatus {
    Open,
    Requested,
    Installing,
    Finished,
    Stopped,
    Unknown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum OfferOutcome {
    Installed(String),
    Stopped,
}

pub(in crate::market) struct Stop {
    pub(super) by_id: bool,
    state: AtomicU8,
    wake: Notify,
}

impl Stop {
    pub(super) fn new(by_id: bool) -> Self {
        Self { by_id, state: AtomicU8::new(OPEN), wake: Notify::new() }
    }

    fn status(&self) -> StopStatus {
        match self.state.load(Ordering::Acquire) {
            OPEN => StopStatus::Open,
            REQUESTED => StopStatus::Requested,
            INSTALLING => StopStatus::Installing,
            FINISHED => StopStatus::Finished,
            STOPPED => StopStatus::Stopped,
            _ => StopStatus::Unknown,
        }
    }

    fn claim(&self, next: u8) -> bool {
        self.state.compare_exchange(OPEN, next, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    pub(super) fn cancel(&self) -> StopStatus {
        if self.claim(REQUESTED) {
            self.wake.notify_one();
            StopStatus::Requested
        } else {
            self.status()
        }
    }

    pub(super) fn is_set(&self) -> bool {
        matches!(self.status(), StopStatus::Requested | StopStatus::Stopped)
    }

    pub(super) async fn cancelled(&self) {
        if !self.is_set() {
            self.wake.notified().await;
        }
    }

    pub(super) fn take_install(&self) -> bool {
        self.claim(INSTALLING)
    }

    pub(super) fn finish(&self) -> bool {
        let old = self.state.try_update(Ordering::AcqRel, Ordering::Acquire, |state| match state {
            OPEN | INSTALLING => Some(FINISHED),
            REQUESTED => Some(STOPPED),
            _ => None,
        });
        matches!(old, Ok(REQUESTED) | Err(STOPPED))
    }
}

#[derive(Clone)]
pub struct OfferStop(Arc<Stop>);

impl OfferStop {
    pub fn cancel(&self) -> StopStatus {
        self.0.cancel()
    }

    pub fn status(&self) -> StopStatus {
        self.0.status()
    }
}

pub struct OfferTicket(pub(super) Arc<Stop>);

impl OfferTicket {
    pub fn new() -> (OfferStop, Self) {
        let stop = Arc::new(Stop::new(false));
        (OfferStop(Arc::clone(&stop)), Self(stop))
    }
}

impl Drop for OfferTicket {
    fn drop(&mut self) {
        let _ = self.0.state.try_update(Ordering::AcqRel, Ordering::Acquire, |state| {
            matches!(state, OPEN | REQUESTED | INSTALLING).then_some(UNKNOWN)
        });
    }
}
