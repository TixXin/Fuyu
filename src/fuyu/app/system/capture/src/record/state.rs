use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_capture::record::{Progress, Recorded, StopReason};

use super::SessionControl;

pub(super) struct PendingEnd {
    pub reason: StopReason,
    pub error: Option<String>,
}

pub(super) struct ActiveSession {
    pub id: u64,
    pub opened: bool,
    pub width: u32,
    pub height: u32,
    pub system_audio: bool,
    pub path: PathBuf,
    pub cancelled: Arc<AtomicBool>,
    pub last_progress: Arc<Mutex<Option<Progress>>>,
    pub pending_end: Option<PendingEnd>,
    pub control: Option<Arc<dyn SessionControl>>,
}

pub(super) struct Finishing {
    pub cancelled: Arc<AtomicBool>,
    done: Mutex<Option<Result<Recorded>>>,
    ready: Condvar,
}

impl Finishing {
    pub fn new(cancelled: Arc<AtomicBool>) -> Arc<Self> {
        Arc::new(Self {
            cancelled,
            done: Mutex::new(None),
            ready: Condvar::new(),
        })
    }

    pub fn complete(&self, result: Result<Recorded>) {
        let mut guard = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(result);
        self.ready.notify_all();
    }

    pub fn wait(&self) -> Result<Recorded> {
        let mut guard = self.done.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.is_none() {
            guard = self.ready.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
        guard
            .clone()
            .unwrap_or_else(|| Err(Error::failed("screen recording finalization did not complete")))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Handout {
    Delivering,
    Delivered,
    Unclaimed,
}

#[derive(Clone, Copy)]
pub(super) struct FinishedEntry {
    pub recorded: Recorded,
    pub handout: Handout,
}

pub(super) enum Found {
    Active(ActiveSession, Option<Subscription>, Arc<Finishing>),
    Finishing(Arc<Finishing>),
    Finished(Recorded),
    Missing,
}

#[derive(Default)]
pub(super) struct State {
    pub active: HashMap<String, ActiveSession>,
    pub finishing: HashMap<(String, u64), Arc<Finishing>>,
    pub finished: HashMap<String, FinishedEntry>,
    pub superseded: HashMap<(String, u64), u64>,
    pub sleep_guard: Option<Subscription>,
}

impl State {
    pub fn take_sleep_if_idle(&mut self) -> Option<Subscription> {
        self.active
            .is_empty()
            .then(|| self.sleep_guard.take())
            .flatten()
    }

    pub fn replace_finished(&mut self, owner: &str) -> Option<u64> {
        match self.finished.remove(owner) {
            Some(old) if old.handout == Handout::Unclaimed => Some(old.recorded.blob),
            Some(old) if old.handout == Handout::Delivering => {
                self.superseded
                    .insert((owner.to_owned(), old.recorded.id), old.recorded.blob);
                None
            }
            Some(_) | None => None,
        }
    }

    pub fn find_for_stop(&mut self, owner: &str, id: u64) -> Found {
        if self
            .active
            .get(owner)
            .is_some_and(|entry| entry.id == id && entry.opened)
        {
            let session = self.active.remove(owner).unwrap();
            let sleep_guard = self.take_sleep_if_idle();
            let finishing = Finishing::new(Arc::clone(&session.cancelled));
            self.finishing
                .insert((owner.to_owned(), id), Arc::clone(&finishing));
            Found::Active(session, sleep_guard, finishing)
        } else if let Some(finishing) = self.finishing.get(&(owner.to_owned(), id)) {
            Found::Finishing(Arc::clone(finishing))
        } else if self
            .finished
            .get(owner)
            .is_some_and(|item| item.recorded.id == id)
        {
            Found::Finished(self.finished.remove(owner).unwrap().recorded)
        } else {
            Found::Missing
        }
    }

    pub fn find_for_cancel(&mut self, owner: &str, id: u64) -> Found {
        if self
            .active
            .get(owner)
            .is_some_and(|entry| entry.id == id)
        {
            let session = self.active.remove(owner).unwrap();
            session.cancelled.store(true, Ordering::SeqCst);
            let sleep_guard = self.take_sleep_if_idle();
            let finishing = Finishing::new(Arc::clone(&session.cancelled));
            Found::Active(session, sleep_guard, finishing)
        } else if let Some(finishing) = self.finishing.get(&(owner.to_owned(), id)) {
            finishing.cancelled.store(true, Ordering::SeqCst);
            Found::Finishing(Arc::clone(finishing))
        } else if self
            .finished
            .get(owner)
            .is_some_and(|item| item.recorded.id == id)
        {
            self.superseded.remove(&(owner.to_owned(), id));
            Found::Finished(self.finished.remove(owner).unwrap().recorded)
        } else {
            Found::Missing
        }
    }

    pub fn drain_late_blobs(&mut self, owner: &str, into: &mut Vec<u64>) {
        if let Some(late) = self.finished.remove(owner) {
            into.push(late.recorded.blob);
        }
        self.superseded.retain(|(who, _), blob| {
            if who == owner {
                into.push(*blob);
                false
            } else {
                true
            }
        });
    }
}
