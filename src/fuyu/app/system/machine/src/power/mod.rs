mod awake;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{Requests, System};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::{Requests, System};

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_machine::power::{Idle, IdleAfter, IdleState, Locked, Source};

pub use awake::{Awakes, Wakefulness};
pub use service::PowerService;

const IDLE_MIN_POLL: Duration = Duration::from_millis(100);
const IDLE_RETURN_POLL: Duration = Duration::from_millis(250);
const IDLE_MAX_POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Sleep,
    Wake,
    Lock,
    Unlock,
    Source,
}

pub fn is_locked() -> Result<bool> {
    #[cfg(windows)]
    return win::session_locked();
    #[cfg(target_os = "macos")]
    return Ok(mac::session_locked());
}

pub fn idle_millis() -> Result<u64> {
    #[cfg(windows)]
    return win::idle_millis();
    #[cfg(target_os = "macos")]
    return mac::idle_millis();
}

pub type Report = Box<dyn Fn(Change) + Send + Sync>;

pub trait Session: Send + Sync {
    fn is_locked(&self) -> Result<bool>;
    fn idle_millis(&self) -> Result<u64>;
    fn on_battery(&self) -> Result<bool>;
    fn lock_screen(&self) -> Result<()>;
    fn sleep(&self) -> Result<()>;
    fn display_off(&self) -> Result<()>;
    fn watch(&self, report: Report) -> Result<Subscription>;
}

type Tell = Arc<dyn Fn() + Send + Sync>;
type Listener = (u64, Change, Tell);

struct Shared {
    session: Arc<dyn Session>,
    poller: Poller,
    listeners: Mutex<Vec<Listener>>,
    watch: Mutex<Weak<Mutex<Subscription>>>,
    next: AtomicU64,
}

pub struct PowerEvents(Arc<Shared>);

impl PowerEvents {
    pub fn new(session: Arc<dyn Session>) -> Self {
        Self::with_poller(session, Poller::default())
    }

    pub fn with_poller(session: Arc<dyn Session>, poller: Poller) -> Self {
        Self(Arc::new(Shared {
            session,
            poller,
            listeners: Mutex::default(),
            watch: Mutex::default(),
            next: AtomicU64::new(0),
        }))
    }

    pub fn is_locked(&self) -> Result<Locked> {
        let locked = self.0.session.is_locked()?;
        Ok(Locked::new(locked))
    }

    pub fn idle(&self) -> Result<Idle> {
        self.0.session.idle_millis().map(Idle::from_millis)
    }

    pub fn source(&self) -> Result<Source> {
        source(self.0.session.as_ref())
    }

    pub fn lock_screen(&self) -> Result<()> {
        self.0.session.lock_screen()
    }

    pub fn sleep(&self) -> Result<()> {
        self.0.session.sleep()
    }

    pub fn display_off(&self) -> Result<()> {
        self.0.session.display_off()
    }

    pub fn watch(&self, change: Change, out: Out<()>) -> Flow {
        let shared = Arc::clone(&self.0);
        hold(move || {
            let tell = move || drop(out.send(&()));
            listen(shared, change, Arc::new(tell))
        })
    }

    pub fn watch_idle(&self, after: IdleAfter, out: Out<IdleState>) -> Flow {
        let shared = Arc::clone(&self.0);
        hold(move || {
            if after.seconds == 0 {
                return Err(Error::invalid(
                    "idle threshold must be at least one second",
                ));
            }
            let threshold_ms = u64::from(after.seconds) * 1_000;
            let first = shared.session.idle_millis()?;
            let latest = Latest::new(out);
            latest.publish(IdleState::new(first >= threshold_ms));
            let session = Arc::clone(&shared.session);
            Ok(shared.poller.add(
                next_idle_wait(Some(first), threshold_ms),
                move || {
                    let current = session.idle_millis().ok();
                    latest.publish_with(|| current.map(|ms| IdleState::new(ms >= threshold_ms)));
                    Some(next_idle_wait(current, threshold_ms))
                },
            ))
        })
    }

    pub fn watch_source(&self, out: Out<Source>) -> Flow {
        let shared = Arc::clone(&self.0);
        hold(move || {
            let latest = Latest::new(out);
            let (session, heard) = (Arc::clone(&shared.session), Arc::clone(&latest));
            let tell = move || heard.publish_with(|| source(session.as_ref()).ok());
            let session = Arc::clone(&shared.session);
            let watch = listen(shared, Change::Source, Arc::new(tell))?;
            latest.publish_with(|| Some(source(session.as_ref()).unwrap_or_default()));
            Ok(watch)
        })
    }
}

fn next_idle_wait(idle_ms: Option<u64>, threshold_ms: u64) -> Duration {
    match idle_ms {
        Some(ms) if ms < threshold_ms => {
            Duration::from_millis(threshold_ms - ms).clamp(IDLE_MIN_POLL, IDLE_MAX_POLL)
        }
        Some(_) => IDLE_RETURN_POLL,
        None => IDLE_MAX_POLL,
    }
}

fn source(session: &dyn Session) -> Result<Source> {
    let battery = session.on_battery()?;
    Ok(Source::new(battery))
}

fn listen(shared: Arc<Shared>, change: Change, tell: Tell) -> Result<Subscription> {
    let id = shared.next.fetch_add(1, Ordering::SeqCst);
    lock(&shared.listeners).push((id, change, tell));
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
    let fits =
        |wanted: Change| wanted == change || (wanted == Change::Source && change == Change::Wake);
    let wanted: Vec<Tell> = lock(&shared.listeners)
        .iter()
        .filter(|listener| fits(listener.1))
        .map(|listener| Arc::clone(&listener.2))
        .collect();
    for tell in wanted {
        tell();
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
