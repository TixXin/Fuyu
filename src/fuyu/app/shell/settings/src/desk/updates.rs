use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::Updater;

#[derive(Default)]
pub(super) struct UpdateSlot {
    updater: Mutex<Option<Arc<dyn Updater>>>,
    dialog: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl UpdateSlot {
    pub fn set_updater(&self, updater: Arc<dyn Updater>) {
        *self.updater.lock().unwrap_or_else(PoisonError::into_inner) = Some(updater);
    }

    pub fn set_dialog(&self, open: impl Fn() + Send + Sync + 'static) {
        let _ = self.dialog.set(Box::new(open));
    }

    pub fn updater(&self) -> Option<Arc<dyn Updater>> {
        self.updater.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn pick(&self, version: Option<String>) {
        if let Some(updater) = self.updater() {
            updater.pick(version);
        }
    }

    pub fn skip(&self, version: Option<String>) -> Result<(), String> {
        self.updater().map_or(Ok(()), |updater| updater.skip(version))
    }

    pub fn snooze(&self, version: String) {
        if let Some(updater) = self.updater() {
            updater.snooze(version);
        }
    }

    pub fn open_dialog(&self) {
        if let Some(open) = self.dialog.get() {
            open();
        }
    }

    pub fn take_betas(&self, on: bool) -> Result<(), String> {
        self.updater().map_or(Ok(()), |updater| updater.take_betas(on))
    }
}
