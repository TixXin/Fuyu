mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError, Weak,
    atomic::{AtomicU64, Ordering},
};

use app_system_base::{
    Result,
    contract::Out,
    flow::{Flow, hold},
    subscription::Subscription,
};
use fuyu_system_machine::power::Locked;

pub use service::PowerService;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Sleep,
    Wake,
    Lock,
    Unlock,
}

pub type Report = Box<dyn Fn(Change) + Send + Sync>;

pub trait Session: Send + Sync {
    fn is_locked(&self) -> Result<bool>;
    fn watch(&self, report: Report) -> Result<Subscription>;
}

type Listener = (u64, Change, Arc<Out<()>>);

struct Shared {
    session: Arc<dyn Session>,
    listeners: Mutex<Vec<Listener>>,
    watch: Mutex<Weak<Mutex<Subscription>>>,
    next: AtomicU64,
}

pub struct PowerEvents(Arc<Shared>);

impl PowerEvents {
    pub fn new(session: Arc<dyn Session>) -> Self {
        Self(Arc::new(Shared {
            session,
            listeners: Mutex::default(),
            watch: Mutex::default(),
            next: AtomicU64::new(0),
        }))
    }

    pub fn is_locked(&self) -> Result<Locked> {
        let locked = self.0.session.is_locked()?;
        Ok(Locked { locked })
    }

    pub fn watch(&self, change: Change, out: Out<()>) -> Flow {
        let shared = Arc::clone(&self.0);
        hold(move || listen(shared, change, out))
    }
}

fn listen(shared: Arc<Shared>, change: Change, out: Out<()>) -> Result<Subscription> {
    let id = shared.next.fetch_add(1, Ordering::SeqCst);
    lock(&shared.listeners).push((id, change, Arc::new(out)));
    let watch = match watch(&shared) {
        Ok(watch) => watch,
        Err(error) => {
            forget(&shared, id);
            return Err(error);
        }
    };
    Ok(Subscription::new(move || {
        forget(&shared, id);
        let _stopping = lock(&shared.watch);
        drop(watch);
    }))
}

fn watch(shared: &Arc<Shared>) -> Result<Arc<Mutex<Subscription>>> {
    let mut current = lock(&shared.watch);
    if let Some(watch) = current.upgrade() {
        return Ok(watch);
    }
    let heard = Arc::downgrade(shared);
    let watch = shared.session.watch(Box::new(move |change| {
        if let Some(shared) = heard.upgrade() {
            tell(&shared, change);
        }
    }))?;
    let watch = Arc::new(Mutex::new(watch));
    *current = Arc::downgrade(&watch);
    Ok(watch)
}

fn tell(shared: &Shared, change: Change) {
    let wanted: Vec<Arc<Out<()>>> = lock(&shared.listeners)
        .iter()
        .filter(|listener| listener.1 == change)
        .map(|listener| Arc::clone(&listener.2))
        .collect();
    for out in wanted {
        let _ = out.send(&());
    }
}

fn forget(shared: &Shared, id: u64) {
    let removed: Vec<Listener> = {
        let mut listeners = lock(&shared.listeners);
        let (gone, kept) = std::mem::take(&mut *listeners)
            .into_iter()
            .partition(|listener| listener.0 == id);
        *listeners = kept;
        gone
    };
    drop(removed);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
