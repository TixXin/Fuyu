#[cfg(any(windows, test))]
mod numpad;
mod parse;
mod press;
mod rule;
mod service;
mod shortcuts;

#[cfg(windows)]
#[path = "hook/win.rs"]
mod hook;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use mac::Notice;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::{
    Code, Error, Result,
    contract::Out,
    flow::{Flow, PerPlugin},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_input::hotkey::{
    Check, Conflict, Conflicts, Grab, Hit, MAX_HOTKEYS, MAX_ID, RECORD_LIMIT_MS, Reason, Recorded,
    Register, Unregister,
};

pub use parse::Accelerator;
pub use press::{Front, OnShortcut, Press as OnCommandPress, Select};
pub use service::HotkeyService;
pub use shortcuts::{Shortcut, Shortcuts, Unheld};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Down,
    Up,
}

pub type OnPress = Arc<dyn Fn(Press) + Send + Sync>;
pub type OnRecorded = Arc<dyn Fn(Option<Accelerator>) + Send + Sync>;

pub trait Keyboard: Send + Sync {
    fn claim(&self, accelerator: Accelerator, force: bool, on: OnPress) -> Result<Subscription>;
    fn record(&self, done: OnRecorded) -> Result<Subscription>;

    fn can_force(&self, accelerator: Accelerator) -> bool {
        rule::can_force(accelerator)
    }

    fn probe(&self, accelerator: Accelerator) -> Result<()> {
        self.claim(accelerator, false, Arc::new(|_| {})).map(drop)
    }
}

struct Held {
    accelerator: Accelerator,
    force: bool,
    claim: Claim,
}

enum Claim {
    Pending(Arc<()>),
    Live { _subscription: Subscription },
}

struct Recording {
    session: u64,
    owner: String,
    parts: Vec<Subscription>,
}

#[derive(Default)]
struct Recorder {
    last: u64,
    now: Option<Recording>,
}

type Id = (String, String);

#[derive(Clone, Default)]
struct Sinks {
    pressed: PerPlugin<Hit>,
    released: PerPlugin<Hit>,
    recorded: PerPlugin<Recorded>,
}

pub struct Hotkeys {
    keyboard: Arc<dyn Keyboard>,
    sinks: Sinks,
    poller: Poller,
    held: Mutex<HashMap<Id, Held>>,
    recorder: Arc<Mutex<Recorder>>,
    record_limit: Duration,
}

impl Hotkeys {
    pub fn new(keyboard: Arc<dyn Keyboard>, poller: Poller) -> Self {
        Self {
            keyboard,
            sinks: Sinks::default(),
            poller,
            held: Mutex::default(),
            recorder: Arc::default(),
            record_limit: Duration::from_millis(RECORD_LIMIT_MS),
        }
    }

    pub fn pressed(&self, owner: &str, out: Out<Hit>) -> Flow {
        self.sinks.pressed.listen(owner, out)
    }

    pub fn released(&self, owner: &str, out: Out<Hit>) -> Flow {
        self.sinks.released.listen(owner, out)
    }

    pub fn recorded(&self, owner: &str, out: Out<Recorded>) -> Flow {
        self.sinks.recorded.listen(owner, out)
    }

    pub fn register(&self, owner: &str, request: Register) -> Result<()> {
        check_id(&request.id)?;
        let accelerator = Accelerator::parse(&request.accelerator)
            .ok_or_else(|| Error::invalid("that is not a shortcut"))?;
        let force = request.force && self.keyboard.can_force(accelerator);
        let on = self.press(owner, &request.id);
        self.hold(owner, &request.id, accelerator, force, on)
    }

    pub fn bind(
        &self,
        owner: &str,
        id: &str,
        accelerator: &str,
        force: bool,
        pressed: impl Fn() + Send + Sync + 'static,
    ) -> Result<()> {
        check_id(id)?;
        let accelerator = Accelerator::parse(accelerator)
            .ok_or_else(|| Error::invalid("that is not a shortcut"))?;
        let on: OnPress = Arc::new(move |press| {
            if press == Press::Down {
                pressed();
            }
        });
        self.hold(owner, id, accelerator, force && self.keyboard.can_force(accelerator), on)
    }

    pub fn bind_edges(&self, owner: &str, shortcut: &str, on: OnPress) -> Result<()> {
        check_id(shortcut)?;
        let accelerator = Accelerator::parse(shortcut)
            .ok_or_else(|| Error::invalid("that is not a shortcut"))?;
        let key = (owner.to_owned(), shortcut.to_owned());
        let token = Arc::new(());
        {
            let mut held = lock(&self.held);
            if held.contains_key(&key) {
                return Err(Error::busy("that shortcut is already in use"));
            }
            check_free(&held, &key, accelerator)?;
            held.insert(key.clone(), Held {
                accelerator,
                force: false,
                claim: Claim::Pending(Arc::clone(&token)),
            });
        }
        let claim = self.keyboard.claim(accelerator, false, on);
        let mut held = lock(&self.held);
        let Some(entry) = held.get_mut(&key).filter(|entry| {
            matches!(&entry.claim, Claim::Pending(id) if Arc::ptr_eq(id, &token))
        }) else {
            drop(held);
            return Err(Error::gone("the shortcut was released"));
        };
        match claim {
            Ok(subscription) => {
                entry.claim = Claim::Live { _subscription: subscription };
                Ok(())
            }
            Err(error) => {
                held.remove(&key);
                Err(error)
            }
        }
    }

    pub fn grab(&self, owner: &str, request: Grab) -> Result<()> {
        check_id(&request.id)?;
        let on = self.press(owner, &request.id);
        self.hold(owner, &request.id, Accelerator::ESCAPE, false, on)
    }

    pub fn hold_escape(&self, owner: &str, id: &str, pressed: impl Fn() + Send + Sync + 'static) -> Result<()> {
        check_id(id)?;
        let on: OnPress = Arc::new(move |press| {
            if press == Press::Down {
                pressed();
            }
        });
        self.hold(owner, id, Accelerator::ESCAPE, false, on)
    }

    pub fn unregister(&self, owner: &str, request: Unregister) -> Result<()> {
        check_id(&request.id)?;
        let removed = lock(&self.held).remove(&(owner.to_owned(), request.id));
        drop(removed);
        Ok(())
    }

    pub fn conflicts(&self, owner: &str, request: Check) -> Result<Conflicts> {
        if request.accelerators.len() > MAX_HOTKEYS {
            return Err(Error::invalid("too many shortcuts to check at once"));
        }
        let held = lock(&self.held);
        let mut conflicts = Vec::new();
        for text in request.accelerators {
            let reason = match Accelerator::parse(&text) {
                None => Some(Reason::Invalid),
                Some(accelerator) => {
                    let holder = held
                        .iter()
                        .find(|(_, held)| held.accelerator == accelerator);
                    match holder {
                        Some(((holder, _), _)) => (holder != owner).then_some(Reason::Taken),
                        None => self.probe(accelerator)?,
                    }
                }
            };
            if let Some(reason) = reason {
                conflicts.push(Conflict::new(text, reason));
            }
        }
        Ok(Conflicts::new(conflicts))
    }

    pub fn record(&self, owner: &str) -> Result<()> {
        let (session, previous) = {
            let mut recorder = lock(&self.recorder);
            if recorder.now.as_ref().is_some_and(|now| now.owner == owner) {
                return Ok(());
            }
            recorder.last += 1;
            let session = recorder.last;
            let previous = recorder.now.replace(Recording {
                session,
                owner: owner.to_owned(),
                parts: Vec::new(),
            });
            (session, previous)
        };
        if let Some(previous) = previous {
            tell(&self.sinks, &previous.owner, None);
            drop(previous);
        }
        let recorder = Arc::downgrade(&self.recorder);
        let sinks = self.sinks.clone();
        let done: OnRecorded = Arc::new(move |accelerator| {
            if let Some(recorder) = recorder.upgrade() {
                finish(&recorder, &sinks, session, accelerator);
            }
        });
        let hook = match self.keyboard.record(Arc::clone(&done)) {
            Ok(hook) => hook,
            Err(error) => {
                let failed = take(&self.recorder, |now| now.session == session);
                drop(failed);
                return Err(error);
            }
        };
        let limit = self.poller.add(self.record_limit, move || {
            done(None);
            None
        });
        let mut recorder = lock(&self.recorder);
        match recorder.now.as_mut() {
            Some(now) if now.session == session => now.parts = vec![hook, limit],
            _ => {
                drop(recorder);
                drop((hook, limit));
            }
        }
        Ok(())
    }

    pub fn stop_recording(&self, owner: &str) -> Result<()> {
        let stopped = take(&self.recorder, |now| now.owner == owner);
        if let Some(stopped) = stopped {
            tell(&self.sinks, &stopped.owner, None);
        }
        Ok(())
    }

    pub fn release(&self, owner: &str) {
        let recording = take(&self.recorder, |now| now.owner == owner);
        drop(recording);
        let released: Vec<Held> = {
            let mut held = lock(&self.held);
            let ids: Vec<Id> = held.keys().filter(|id| id.0 == owner).cloned().collect();
            ids.iter().filter_map(|id| held.remove(id)).collect()
        };
        drop(released);
    }

    fn hold(
        &self,
        owner: &str,
        id: &str,
        accelerator: Accelerator,
        force: bool,
        on: OnPress,
    ) -> Result<()> {
        let key = (owner.to_owned(), id.to_owned());
        let mut held = lock(&self.held);
        if let Some(old) = held.get(&key) {
            if matches!(old.claim, Claim::Pending(_)) {
                return Err(Error::busy("that shortcut is already in use"));
            }
            if old.accelerator == accelerator && old.force == force {
                return Ok(());
            }
        }
        check_free(&held, &key, accelerator)?;
        let claim = self.keyboard.claim(accelerator, force, on)?;
        let old = held.insert(
            key,
            Held {
                accelerator,
                force,
                claim: Claim::Live { _subscription: claim },
            },
        );
        drop(held);
        drop(old);
        Ok(())
    }

    fn press(&self, owner: &str, id: &str) -> OnPress {
        let sinks = self.sinks.clone();
        let owner = owner.to_owned();
        let hit = Hit::new(id.to_owned());
        Arc::new(move |press| {
            let sink = match press {
                Press::Down => &sinks.pressed,
                Press::Up => &sinks.released,
            };
            sink.send(&owner, &hit);
        })
    }

    fn probe(&self, accelerator: Accelerator) -> Result<Option<Reason>> {
        match self.keyboard.probe(accelerator) {
            Ok(()) => Ok(None),
            Err(error) if error.code == Code::Busy => Ok(Some(Reason::Taken)),
            Err(error) if error.code == Code::Unsupported => Ok(Some(Reason::Invalid)),
            Err(error) => Err(error),
        }
    }
}

fn check_free(held: &HashMap<Id, Held>, key: &Id, accelerator: Accelerator) -> Result<()> {
    if !held.contains_key(key) && held.keys().filter(|id| id.0 == key.0).count() >= MAX_HOTKEYS {
        return Err(Error::busy("too many shortcuts are held"));
    }
    if held.iter().any(|(other, held)| other != key && held.accelerator == accelerator) {
        return Err(Error::busy("that shortcut is already in use"));
    }
    Ok(())
}

fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > MAX_ID {
        return Err(Error::invalid("the id is empty or too long"));
    }
    Ok(())
}

fn take(recorder: &Mutex<Recorder>, wanted: impl FnOnce(&Recording) -> bool) -> Option<Recording> {
    let mut recorder = lock(recorder);
    if recorder.now.as_ref().is_some_and(wanted) {
        recorder.now.take()
    } else {
        None
    }
}

fn finish(
    recorder: &Mutex<Recorder>,
    sinks: &Sinks,
    session: u64,
    accelerator: Option<Accelerator>,
) {
    let done = take(recorder, |now| now.session == session);
    if let Some(done) = done {
        tell(sinks, &done.owner, accelerator);
        drop(done.parts);
    }
}

fn tell(sinks: &Sinks, owner: &str, accelerator: Option<Accelerator>) {
    let recorded = Recorded::new(accelerator.map(|accelerator| accelerator.label()));
    sinks.recorded.send(owner, &recorded);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
