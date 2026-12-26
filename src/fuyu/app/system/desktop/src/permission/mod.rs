mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    any::Any,
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, hold},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_desktop::permission::{
    ACCESSIBILITY, AUTOMATION, Changed, NAMES, NOTIFICATIONS, PASTEBOARD, SCREEN_RECORDING, State,
};

pub use service::PermissionService;

const WATCHED: [&str; 3] = [ACCESSIBILITY, SCREEN_RECORDING, PASTEBOARD];
const MOST_PROGRAMS: usize = 32;
const LONGEST_TARGET: usize = 1024;

pub type Turn = Arc<dyn Fn() -> Option<Box<dyn Any>> + Send + Sync>;

pub trait Grants: Send + Sync + 'static {
    fn look(&self, name: &str, target: Option<&str>) -> Option<State>;
    fn page(&self, name: &str) -> Option<&'static str>;
    fn open(&self, page: &str) -> Result<()>;
}

#[derive(Debug, Clone, Copy)]
pub struct Pace {
    pub soon: Duration,
    pub usual: Duration,
    pub after_opening: Duration,
    pub once_in: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            soon: Duration::from_secs(2),
            usual: Duration::from_secs(30),
            after_opening: Duration::from_secs(180),
            once_in: Duration::from_secs(10),
        }
    }
}

type Key = (&'static str, Option<String>);

#[derive(Default)]
struct Watch {
    seen: BTreeMap<Key, State>,
    listeners: BTreeMap<u64, Out<Changed>>,
    next: u64,
    round: u64,
    task: Option<Subscription>,
    opened: BTreeMap<&'static str, Instant>,
}

impl Watch {
    fn note(&mut self, key: Key, state: State) {
        let programs = self.seen.keys().filter(|key| key.1.is_some()).count();
        if key.1.is_some() && programs >= MOST_PROGRAMS && !self.seen.contains_key(&key) {
            return;
        }
        let before = self.seen.insert(key.clone(), state);
        if before.is_some_and(|before| before != state) {
            let told = Changed {
                name: key.0.to_owned(),
                target: key.1,
                state,
            };
            for out in self.listeners.values() {
                let _ = out.send(&told);
            }
        }
    }

    fn lacks_something(&self) -> bool {
        self.seen.values().any(|state| *state == State::Missing)
    }
}

pub struct Permissions {
    notifications: Option<fn() -> Option<State>>,
    grants: Arc<dyn Grants>,
    poller: Poller,
    pace: Pace,
    watch: Mutex<Watch>,
}

fn known(name: &str) -> Result<&'static str> {
    NAMES
        .into_iter()
        .find(|known| *known == name)
        .ok_or_else(|| Error::invalid("no such permission"))
}

impl Permissions {
    pub fn new(grants: Arc<dyn Grants>, poller: Poller) -> Self {
        Self::paced(grants, poller, Pace::default())
    }

    pub fn paced(grants: Arc<dyn Grants>, poller: Poller, pace: Pace) -> Self {
        Self {
            notifications: None,
            grants,
            poller,
            pace,
            watch: Mutex::default(),
        }
    }

    pub fn with_notifications(mut self, read: fn() -> Option<State>) -> Self {
        self.notifications = Some(read);
        self.lock().note((NOTIFICATIONS, None), State::Unknown);
        self
    }

    fn look(&self, name: &str, target: Option<&str>) -> Option<State> {
        if name == NOTIFICATIONS && let Some(read) = self.notifications {
            return read();
        }
        self.grants.look(name, target)
    }

    fn lock(&self) -> MutexGuard<'_, Watch> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(self: &Arc<Self>, name: &str, target: Option<&str>) -> Result<State> {
        let name = known(name)?;
        let target = target
            .map(str::trim)
            .filter(|target| name == AUTOMATION && !target.is_empty());
        if target.is_some_and(|target| target.len() > LONGEST_TARGET) {
            return Err(Error::invalid("the target is too long"));
        }
        let Some(state) = self.look(name, target) else {
            let key = (name, target.map(str::to_owned));
            let last = self.lock().seen.get(&key).copied();
            return Ok(last.unwrap_or(State::Unknown));
        };
        if WATCHED.contains(&name) || target.is_some() || (name == NOTIFICATIONS && self.notifications.is_some()) {
            let mut watch = self.lock();
            watch.note((name, target.map(str::to_owned)), state);
            if watch.task.is_none() && !watch.listeners.is_empty() && watch.lacks_something() {
                let wait = self.wait(&watch);
                self.arm(&mut watch, wait);
            }
        }
        Ok(state)
    }

    pub fn open_settings(self: &Arc<Self>, name: &str) -> Result<()> {
        let name = known(name)?;
        let page = self.grants.page(name).ok_or_else(|| {
            Error::unsupported("there is no page of the system settings for this here")
        })?;
        {
            let mut watch = self.lock();
            let last = watch.opened.get(name);
            if last.is_some_and(|at| at.elapsed() < self.pace.once_in) {
                return Ok(());
            }
            watch.opened.insert(name, Instant::now());
        }
        self.grants.open(page).inspect_err(|_| {
            self.lock().opened.remove(name);
        })?;
        let mut watch = self.lock();
        if !watch.listeners.is_empty() {
            self.arm(&mut watch, self.pace.soon);
        }
        Ok(())
    }

    pub fn watch(self: &Arc<Self>, out: Out<Changed>) -> Flow {
        let permissions = Arc::clone(self);
        hold(move || Ok(permissions.listen(out)))
    }

    pub fn listen(self: &Arc<Self>, out: Out<Changed>) -> Subscription {
        let id = {
            let mut watch = self.lock();
            watch.next += 1;
            let id = watch.next;
            watch.listeners.insert(id, out);
            if watch.task.is_none() {
                self.arm(&mut watch, Duration::ZERO);
            }
            id
        };
        let permissions = Arc::clone(self);
        Subscription::new(move || permissions.leave(id))
    }

    fn leave(&self, id: u64) {
        let mut watch = self.lock();
        watch.listeners.remove(&id);
        if watch.listeners.is_empty() {
            watch.round += 1;
            watch.task = None;
        }
    }

    fn arm(self: &Arc<Self>, watch: &mut Watch, first: Duration) {
        watch.round += 1;
        let round = watch.round;
        let permissions = Arc::downgrade(self);
        watch.task = Some(
            self.poller
                .add(first, move || permissions.upgrade()?.look_around(round)),
        );
    }

    fn wait(&self, watch: &Watch) -> Duration {
        let mut opened = watch.opened.values();
        if opened.any(|at| at.elapsed() < self.pace.after_opening) {
            self.pace.soon
        } else {
            self.pace.usual
        }
    }

    fn look_around(&self, round: u64) -> Option<Duration> {
        let keys: Vec<Key> = {
            let watch = self.lock();
            if watch.round != round {
                return None;
            }
            let programs = watch.seen.keys().filter(|key| key.1.is_some()).cloned();
            let own = WATCHED.into_iter().map(|name| (name, None));
            let notifications = self.notifications.map(|_| (NOTIFICATIONS, None));
            own.chain(notifications).chain(programs).collect()
        };
        let looks: Vec<(Key, State)> = keys
            .into_iter()
            .filter_map(|key| {
                let state = self.look(key.0, key.1.as_deref())?;
                Some((key, state))
            })
            .collect();
        let mut watch = self.lock();
        if watch.round != round {
            return None;
        }
        for (key, state) in looks {
            watch.note(key, state);
        }
        if watch.lacks_something() {
            return Some(self.wait(&watch));
        }
        watch.task = None;
        None
    }
}

#[cfg(test)]
mod tests;
