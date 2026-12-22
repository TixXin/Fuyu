use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

static OUTDATED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static CLOCK_OFF: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(super) fn note(host: &str, signed: bool) {
    CLOCK_OFF.lock().unwrap_or_else(PoisonError::into_inner).remove(host);
    let mut outdated = OUTDATED.lock().unwrap_or_else(PoisonError::into_inner);
    if signed {
        outdated.remove(host);
    } else if !outdated.contains(host) {
        outdated.insert(host.to_string());
    }
}

pub(super) fn note_clock_off(host: &str) {
    CLOCK_OFF.lock().unwrap_or_else(PoisonError::into_inner).insert(host.to_string());
}

pub fn clock_off(host: &str) -> bool {
    CLOCK_OFF.lock().unwrap_or_else(PoisonError::into_inner).contains(host)
}

pub fn outdated(host: &str) -> bool {
    OUTDATED.lock().unwrap_or_else(PoisonError::into_inner).contains(host)
}
