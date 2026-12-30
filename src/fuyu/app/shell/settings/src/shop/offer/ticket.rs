use std::sync::{Arc, atomic::{AtomicU8, Ordering}};

use futures::future::BoxFuture;

use super::PutError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopStatus {
    Requested,
    Stopped,
    Installing,
    Finished,
    Unsupported,
    Unknown,
}

pub struct StopStates {
    pub requested: StopStatus,
    pub stopped: StopStatus,
    pub installing: StopStatus,
    pub finished: StopStatus,
    pub unsupported: StopStatus,
    pub unknown: StopStatus,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PutOutcome {
    Installed(String),
    Stopped,
    Unknown,
}

pub type CheckedPutTask = BoxFuture<'static, Result<PutOutcome, PutError>>;
pub type SellerTask = BoxFuture<'static, Result<Option<String>, PutError>>;
type Cancel = Box<dyn Fn() -> StopStatus + Send + Sync>;

const QUEUED: u8 = 0;
const REQUESTED: u8 = 1;
const ACTIVE: u8 = 2;
const STOPPED: u8 = 3;
const FINISHED: u8 = 4;
const UNKNOWN: u8 = 5;

struct State {
    phase: AtomicU8,
    cancel: Cancel,
}

#[derive(Clone)]
pub struct PutStop(Arc<State>);

impl PutStop {
    pub fn cancel(&self) -> StopStatus {
        match self.0.phase.compare_exchange(QUEUED, REQUESTED, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) | Err(REQUESTED) => StopStatus::Requested,
            Err(ACTIVE) => (self.0.cancel)(),
            Err(STOPPED) => StopStatus::Stopped,
            Err(FINISHED) => StopStatus::Finished,
            Err(_) => StopStatus::Unknown,
        }
    }

    pub fn same_request(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

pub(super) struct Pending(Arc<State>);

impl Pending {
    pub(super) fn new<W, C>(
        checked: bool,
        open: fn(StopStates) -> (W, C),
    ) -> (PutStop, Self, Option<W>)
    where
        C: Fn() -> StopStatus + Send + Sync + 'static,
    {
        let (worker, cancel): (Option<W>, Cancel) = if checked {
            let (worker, cancel) = open(StopStates {
                requested: StopStatus::Requested,
                stopped: StopStatus::Stopped,
                installing: StopStatus::Installing,
                finished: StopStatus::Finished,
                unsupported: StopStatus::Unsupported,
                unknown: StopStatus::Unknown,
            });
            (Some(worker), Box::new(cancel))
        } else {
            (None, Box::new(|| StopStatus::Unsupported))
        };
        let state = Arc::new(State { phase: AtomicU8::new(QUEUED), cancel });
        (PutStop(Arc::clone(&state)), Self(state), worker)
    }

    pub(super) fn run<F>(
        self,
        prepare: impl FnOnce() -> Result<F, PutError> + Send + 'static,
    ) -> CheckedPutTask
    where
        F: FnOnce() -> SellerTask + Send,
    {
        Box::pin(async move {
            if self.0.phase.load(Ordering::Acquire) == REQUESTED {
                self.0.phase.store(STOPPED, Ordering::Release);
                return Ok(PutOutcome::Stopped);
            }
            let ready = prepare();
            let next = if ready.is_ok() { ACTIVE } else { FINISHED };
            if self.0.phase.compare_exchange(QUEUED, next, Ordering::AcqRel, Ordering::Acquire).is_err() {
                self.0.phase.store(STOPPED, Ordering::Release);
                return Ok(PutOutcome::Stopped);
            }
            let start = ready?;
            let result = match start().await {
                Ok(Some(version)) => Ok(PutOutcome::Installed(version)),
                Ok(None) => Ok(PutOutcome::Stopped),
                Err(PutError::Unavailable) => Ok(PutOutcome::Unknown),
                Err(why) => Err(why),
            };
            let phase = match &result {
                Ok(PutOutcome::Stopped) => STOPPED,
                Ok(PutOutcome::Unknown) => UNKNOWN,
                _ => FINISHED,
            };
            self.0.phase.store(phase, Ordering::Release);
            result
        })
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = self.0.phase.try_update(Ordering::AcqRel, Ordering::Acquire, |phase| {
            matches!(phase, QUEUED | REQUESTED).then_some(UNKNOWN)
        });
    }
}
