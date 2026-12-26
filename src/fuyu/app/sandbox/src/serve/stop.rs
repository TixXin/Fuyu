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
        self.ended.notify_waiters();
    }

    pub fn over(&self) -> bool {
        self.over.load(Ordering::SeqCst)
    }

    pub async fn ended_within(&self, limit: Duration) -> bool {
        let notified = self.ended.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        self.over()
            || tokio::time::timeout(limit, notified)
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

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, mpsc},
        thread,
    };

    use super::*;

    #[test]
    fn a_rest_of_an_hour_ends_as_soon_as_it_is_forced() {
        let stop = Arc::new(Stop::default());
        let (tell, heard) = mpsc::channel();
        let theirs = Arc::clone(&stop);
        thread::spawn(move || {
            tell.send("resting").unwrap();
            theirs.rest(Duration::from_secs(60 * 60));
            tell.send("awake").unwrap();
        });
        let next = || heard.recv_timeout(Duration::from_secs(60)).ok();
        assert_eq!(next(), Some("resting"));
        thread::sleep(Duration::from_millis(100));
        assert!(heard.try_recv().is_err(), "it did not rest");
        stop.force();
        assert_eq!(next(), Some("awake"));
    }

    #[tokio::test]
    async fn finish_wakes_every_waiter_at_once() {
        let stop = Arc::new(Stop::default());
        let first = {
            let stop = Arc::clone(&stop);
            tokio::spawn(async move { stop.ended_within(Duration::from_secs(5)).await })
        };
        let second = {
            let stop = Arc::clone(&stop);
            tokio::spawn(async move { stop.ended_within(Duration::from_secs(5)).await })
        };
        tokio::time::sleep(Duration::from_millis(30)).await;
        stop.finish();
        assert!(first.await.unwrap());
        assert!(second.await.unwrap());
    }
}
