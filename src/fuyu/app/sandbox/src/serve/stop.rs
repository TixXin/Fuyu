use std::{
    sync::{
        Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use super::os;

const FINE: Duration = Duration::from_millis(30);

#[derive(Default)]
pub struct Running(Mutex<Option<os::Thread>>);

pub struct Here<'a>(&'a Running);

impl Running {
    pub fn enter(&self) -> Here<'_> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = os::Thread::current();
        Here(self)
    }

    pub fn interrupt(&self) {
        if let Some(thread) = &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            thread.interrupt();
        }
    }
}

impl Drop for Here<'_> {
    fn drop(&mut self) {
        self.0
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

#[derive(Default)]
pub struct Stop {
    leaving: AtomicBool,
    forced: AtomicBool,
    over: AtomicBool,
    gate: Mutex<()>,
    bell: Condvar,
    ended: tokio::sync::Notify,
}

impl Stop {
    pub fn leave(&self) {
        self.leaving.store(true, Ordering::SeqCst);
    }

    pub fn leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    pub fn force(&self) {
        let gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.forced.store(true, Ordering::SeqCst);
        drop(gate);
        self.bell.notify_all();
    }

    pub fn forced(&self) -> bool {
        self.forced.load(Ordering::SeqCst)
    }

    pub fn finish(&self) {
        self.over.store(true, Ordering::SeqCst);
        self.ended.notify_one();
    }

    pub fn over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    pub async fn ended_within(&self, limit: Duration) -> bool {
        self.over()
            || tokio::time::timeout(limit, self.ended.notified())
                .await
                .is_ok()
            || self.over()
    }

    pub fn rest(&self, length: Duration) {
        let began = Instant::now();
        if length > FINE {
            let gate = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
            drop(
                self.bell
                    .wait_timeout_while(gate, length - FINE, |()| !self.forced()),
            );
        }
        if !self.forced() {
            std::thread::sleep(length.saturating_sub(began.elapsed()));
        }
    }
}
