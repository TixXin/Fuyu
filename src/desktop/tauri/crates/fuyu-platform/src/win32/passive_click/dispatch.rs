use std::{
    panic,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
};

use super::state::PassiveClick;

pub(super) type ClickHandler = Arc<dyn Fn(PassiveClick) + Send + Sync + 'static>;

struct DispatchItem {
    click: PassiveClick,
    handler: ClickHandler,
}

struct DispatchWorker {
    tx: mpsc::Sender<DispatchItem>,
    cancelled: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}

impl DispatchWorker {
    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct DispatchSlot {
    generation: u64,
    handler: ClickHandler,
    worker: Option<DispatchWorker>,
}

struct WorkerAliveGuard(Arc<AtomicBool>);

impl Drop for WorkerAliveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(super) struct ClickDispatcher {
    slot: Mutex<Option<DispatchSlot>>,
}

impl ClickDispatcher {
    pub(super) const fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }

    fn spawn_worker() -> std::io::Result<DispatchWorker> {
        let (tx, rx) = mpsc::channel::<DispatchItem>();
        let cancelled = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_alive = Arc::clone(&alive);
        thread::Builder::new()
            .name("fuyu-passive-click-dispatch".into())
            .spawn(move || {
                let _guard = WorkerAliveGuard(worker_alive);
                while let Ok(item) = rx.recv() {
                    if worker_cancelled.load(Ordering::Acquire) {
                        break;
                    }
                    let _ = panic::catch_unwind(panic::AssertUnwindSafe(|| {
                        (item.handler)(item.click);
                    }));
                }
            })?;
        Ok(DispatchWorker {
            tx,
            cancelled,
            alive,
        })
    }

    pub(super) fn ensure(&self, generation: u64, handler: ClickHandler) -> std::io::Result<()> {
        {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(slot) = guard.as_mut() {
                if slot.worker.as_ref().is_some_and(DispatchWorker::is_alive) {
                    slot.generation = generation;
                    slot.handler = handler;
                    return Ok(());
                }
                if let Some(dead) = slot.worker.take() {
                    dead.cancel();
                }
            }
        }
        let worker = Self::spawn_worker()?;
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = guard.as_mut() {
            if slot.worker.as_ref().is_some_and(DispatchWorker::is_alive) {
                worker.cancel();
                slot.generation = generation;
                slot.handler = handler;
                return Ok(());
            }
            if let Some(dead) = slot.worker.take() {
                dead.cancel();
            }
            slot.generation = generation;
            slot.handler = handler;
            slot.worker = Some(worker);
        } else {
            *guard = Some(DispatchSlot {
                generation,
                handler,
                worker: Some(worker),
            });
        }
        Ok(())
    }

    pub(super) fn clear(&self) {
        let removed = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(worker) = guard.as_ref().and_then(|slot| slot.worker.as_ref()) {
                worker.cancel();
            }
            guard.take()
        };
        drop(removed);
    }

    pub(super) fn clear_for(&self, generation: u64) {
        let removed = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if guard
                .as_ref()
                .is_some_and(|slot| slot.generation == generation)
            {
                let removed = guard.take();
                if let Some(worker) = removed.as_ref().and_then(|slot| slot.worker.as_ref()) {
                    worker.cancel();
                }
                removed
            } else {
                None
            }
        };
        drop(removed);
    }

    pub(super) fn dispatch(&self, click: PassiveClick) -> bool {
        let retry = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(slot) = guard.as_mut() else {
                return false;
            };
            let item = DispatchItem {
                click,
                handler: Arc::clone(&slot.handler),
            };
            if let Some(worker) = slot.worker.as_ref() {
                if worker.is_alive() {
                    match worker.tx.send(item) {
                        Ok(()) => return true,
                        Err(mpsc::SendError(unsent)) => {
                            if let Some(dead) = slot.worker.take() {
                                dead.cancel();
                            }
                            (slot.generation, unsent)
                        }
                    }
                } else {
                    if let Some(dead) = slot.worker.take() {
                        dead.cancel();
                    }
                    (slot.generation, item)
                }
            } else {
                (slot.generation, item)
            }
        };
        let (generation, item) = retry;
        let Ok(new_worker) = Self::spawn_worker() else {
            return false;
        };
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(slot) = guard.as_mut() else {
            new_worker.cancel();
            return false;
        };
        if slot.generation != generation {
            new_worker.cancel();
            return false;
        }
        if let Some(existing) = slot.worker.as_ref() {
            if existing.is_alive() {
                new_worker.cancel();
                return existing.tx.send(item).is_ok();
            }
            if let Some(dead) = slot.worker.take() {
                dead.cancel();
            }
        }
        let sent = new_worker.tx.send(item).is_ok();
        if sent {
            slot.worker = Some(new_worker);
        } else {
            new_worker.cancel();
        }
        sent
    }

    #[cfg(test)]
    pub(super) fn hold_lock_for_test<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        f()
    }

    #[cfg(test)]
    pub(super) fn inject_dead_worker_for_test(
        &self,
        generation: u64,
        handler: ClickHandler,
        marked_alive: bool,
    ) {
        let (tx, rx) = mpsc::channel::<DispatchItem>();
        drop(rx);
        let dead = DispatchWorker {
            tx,
            cancelled: Arc::new(AtomicBool::new(false)),
            alive: Arc::new(AtomicBool::new(marked_alive)),
        };
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(old) = guard.as_ref().and_then(|slot| slot.worker.as_ref()) {
            old.cancel();
        }
        *guard = Some(DispatchSlot {
            generation,
            handler,
            worker: Some(dead),
        });
    }
}
