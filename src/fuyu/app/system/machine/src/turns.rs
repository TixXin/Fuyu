use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

#[derive(Default)]
pub(crate) struct Turns(Mutex<BTreeMap<String, Turn>>);

#[derive(Clone, Default)]
pub(crate) struct Turn(Arc<Mutex<()>>);

impl Turns {
    pub fn of(&self, plugin: &str) -> Turn {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        turns.entry(plugin.to_owned()).or_default().clone()
    }
}

impl Turn {
    pub fn take(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
