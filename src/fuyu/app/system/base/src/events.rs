use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

pub trait Events: Send + Sync {
    fn emit(&self, owner: &str, service: &str, event: &str, body: Value) -> bool;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emitted {
    pub owner: String,
    pub service: String,
    pub event: String,
    pub body: Value,
}

#[derive(Default)]
pub struct Recorder {
    seen: Mutex<Vec<Emitted>>,
    refuse: Mutex<bool>,
}

impl Recorder {
    pub fn take(&self) -> Vec<Emitted> {
        std::mem::take(&mut *lock(&self.seen))
    }

    pub fn refuse(&self, refuse: bool) {
        *lock(&self.refuse) = refuse;
    }
}

impl Events for Recorder {
    fn emit(&self, owner: &str, service: &str, event: &str, body: Value) -> bool {
        if *lock(&self.refuse) {
            return false;
        }
        lock(&self.seen).push(Emitted {
            owner: owner.to_owned(),
            service: service.to_owned(),
            event: event.to_owned(),
            body,
        });
        true
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
