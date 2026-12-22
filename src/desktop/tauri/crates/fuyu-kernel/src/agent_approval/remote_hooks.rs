use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

static OUTDATED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(super) fn note(host: &str, signed: bool) {
    let mut outdated = OUTDATED.lock().unwrap_or_else(PoisonError::into_inner);
    if signed {
        outdated.remove(host);
    } else if !outdated.contains(host) {
        outdated.insert(host.to_string());
    }
}

pub fn outdated(host: &str) -> bool {
    OUTDATED.lock().unwrap_or_else(PoisonError::into_inner).contains(host)
}
