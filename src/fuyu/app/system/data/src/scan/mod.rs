mod glob;
mod lines;
mod reader;
mod service;
mod stream;
mod tail;
mod tree;
mod unpack;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};

use app_system_base::{
    Error, Result, blob::Blobs, oneshot, place::Places, poll::Poller, reply::Calls,
    subscription::Subscription,
};

pub use service::ScanService;

type Held = Arc<Mutex<Option<Subscription>>>;

struct Inner {
    places: Places,
    blobs: Blobs,
    poller: Poller,
    copies: Arc<Calls>,
    tails: Mutex<HashMap<u64, (String, Held)>>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Scan {
    inner: Arc<Inner>,
}

impl Scan {
    pub fn new(places: Places, blobs: Blobs) -> Self {
        let inner = Inner {
            places,
            blobs,
            poller: Poller::default(),
            copies: Arc::new(Calls::new(4)),
            tails: Mutex::default(),
            next: AtomicU64::new(1),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn release(&self, owner: &str) {
        self.inner.copies.release(owner);
        let gone: Vec<Held> = {
            let mut tails = self.tails();
            let ids: Vec<u64> = tails
                .iter()
                .filter(|(_, (held_by, _))| held_by == owner)
                .map(|(id, _)| *id)
                .collect();
            ids.iter()
                .filter_map(|id| tails.remove(id))
                .map(|(_, held)| held)
                .collect()
        };
        for held in gone {
            drop(held.lock().unwrap_or_else(PoisonError::into_inner).take());
        }
    }

    fn tails(&self) -> MutexGuard<'_, HashMap<u64, (String, Held)>> {
        self.inner
            .tails
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn number(&self) -> u64 {
        self.inner.next.fetch_add(1, Ordering::SeqCst)
    }
}

struct Cancel(Arc<AtomicBool>);

impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

async fn cancellable(work: impl FnOnce(&AtomicBool) -> Result<()> + Send + 'static) -> Result<()> {
    let cancel = Cancel(Arc::default());
    let flag = Arc::clone(&cancel.0);
    let (give, take) = oneshot::channel();
    thread::Builder::new()
        .name("fuyu-scan".into())
        .spawn(move || give.send(work(&flag)))
        .map_err(|error| Error::failed(error.to_string()))?;
    take.await
        .unwrap_or_else(|| Err(Error::failed("the scan did not finish")))
}

#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod tests;
