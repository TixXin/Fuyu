use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::{poll::Poller, subscription::Subscription};

struct Inside<W> {
    next: u64,
    all: BTreeMap<u64, Arc<W>>,
    polling: Option<Subscription>,
}

pub(super) struct Watchers<W> {
    every: Duration,
    poller: Poller,
    inside: Mutex<Inside<W>>,
}

impl<W: Send + Sync + 'static> Watchers<W> {
    pub fn new(every: Duration) -> Self {
        Self {
            every,
            poller: Poller::default(),
            inside: Mutex::new(Inside {
                next: 0,
                all: BTreeMap::new(),
                polling: None,
            }),
        }
    }

    pub fn all(&self) -> Vec<Arc<W>> {
        self.lock().all.values().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().all.is_empty()
    }

    pub fn join(&self, watcher: W, look: impl Fn() + Send + 'static) -> u64 {
        let every = self.every;
        let (id, replaced) = {
            let mut inside = self.lock();
            inside.next += 1;
            let id = inside.next;
            inside.all.insert(id, Arc::new(watcher));
            let polling = self.poller.add(Duration::ZERO, move || {
                look();
                Some(every)
            });
            (id, inside.polling.replace(polling))
        };
        drop(replaced);
        id
    }

    pub fn leave(&self, id: u64) {
        let (watcher, polling) = {
            let mut inside = self.lock();
            let watcher = inside.all.remove(&id);
            let ended = inside.all.is_empty();
            (watcher, inside.polling.take_if(|_| ended))
        };
        drop((watcher, polling));
    }

    #[cfg(test)]
    pub fn is_polling(&self) -> bool {
        self.poller.is_running()
    }

    fn lock(&self) -> MutexGuard<'_, Inside<W>> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
