use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_kernel::Kernel;

use crate::Source;

pub(crate) type Write = Box<dyn FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send>;

pub(crate) struct Writes<W = Write, Gate = Mutex<()>> {
    pub(crate) waiting: Mutex<VecDeque<W>>,
    pub(crate) writing: Gate,
    pub(crate) kernel: Mutex<Option<Arc<Kernel>>>,
}

impl<W, Gate: Default> Default for Writes<W, Gate> {
    fn default() -> Self {
        Self {
            waiting: Mutex::default(),
            writing: Gate::default(),
            kernel: Mutex::default(),
        }
    }
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<W, Gate> Writes<W, Gate> {
    pub fn push(&self, write: W) {
        lock(&self.waiting).push_back(write);
    }
}

impl Writes {
    pub fn next(&self, source: &dyn Source) -> Result<Option<PathBuf>, String> {
        let _alone = lock(&self.writing);
        let write = lock(&self.waiting).pop_front();
        write.map_or(Ok(None), |write| write(source))
    }

    pub fn rest(&self, source: &dyn Source) {
        while !lock(&self.waiting).is_empty() {
            match self.next(source) {
                Ok(None) => {}
                Ok(Some(aside)) => log::info!(
                    "settings: the file before the change is kept as {}",
                    aside.display()
                ),
                Err(why) => {
                    log::warn!("settings: a change was not saved while the window closed: {why}");
                }
            }
        }
        drop(lock(&self.writing));
    }
}
