use super::{Arc, News, Ordering, Pause, Shared, lock};

impl Shared {
    pub(super) fn queue_resume(self: &Arc<Self>, pause: &Arc<Pause>) -> bool {
        if !self.resume_candidate(&lock(&self.book), pause, true) {
            return false;
        }
        let Some(gate) = pause.live.gate.upgrade() else { return false };
        if pause.waiting.swap(true, Ordering::AcqRel) {
            return true;
        }
        let shared = Arc::downgrade(self);
        let pause = Arc::downgrade(pause);
        self.runtime.spawn(async move {
            let _current = gate.serial.lock().await;
            let Some(pause) = pause.upgrade() else { return };
            pause.waiting.store(false, Ordering::Release);
            let result = Self::resume_locked(shared.clone(), &pause).await;
            let Some(shared) = shared.upgrade() else { return };
            if let Err(error) = result {
                shared.trouble(Some(&pause.id), error);
            }
            shared.tell(News::Plugins);
        });
        true
    }
}
