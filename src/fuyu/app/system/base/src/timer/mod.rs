mod book;
#[cfg(target_os = "macos")]
mod mac;
mod presentation;
mod service;

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use fuyu_system_base::timer::{After, At, Cancel, Due, Every, Notice, Now, SERVICE, event};

use self::book::{Core, Instant, Saved};
use crate::{
    Result,
    clock::Clock,
    events::Events,
    store::{self, Loaded},
};

#[cfg(windows)]
use crate::window::Messages;

pub use presentation::Presentation;
pub use service::TimerService;

const PATIENT_CAP: Duration = Duration::from_secs(30);
const BLIND_CAP: Duration = Duration::from_secs(1);

pub trait DueSink: Send + Sync {
    fn due(&self, owner: &str, due: &Due, notice: &Notice);
    fn dismiss(&self, owner: &str, id: &str);

    fn present(&self, owner: &str, due: &Due, notice: &Notice, ticket: Presentation) {
        ticket.show(|| {
            self.due(owner, due, notice);
            true
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Restored,
    Lost,
    Unreadable,
}

pub struct Setup {
    pub file: Option<PathBuf>,
    pub clock: Arc<dyn Clock>,
    pub events: Arc<dyn Events>,
    pub due: Arc<dyn DueSink>,
    pub threaded: bool,
    #[cfg(windows)]
    pub messages: Option<Arc<Messages>>,
}

struct State {
    core: Core,
    unread: bool,
    released: BTreeSet<String>,
    dirty: bool,
    problem: Option<Problem>,
    running: bool,
    poked: bool,
    stopped: bool,
}

impl State {
    fn needs_save(&self) -> bool {
        self.dirty || !self.released.is_empty()
    }

    fn idle(&self) -> bool {
        !self.needs_save() && !self.unread && self.core.is_idle()
    }
}

struct Inner {
    state: Mutex<State>,
    wake: Condvar,
    delivering: Mutex<()>,
    setup: Setup,
}

pub struct Timer {
    inner: Arc<Inner>,
}

impl Timer {
    pub fn new(setup: Setup) -> Self {
        Self::excluding(setup, BTreeSet::new())
    }

    pub fn excluding(setup: Setup, mut disabled: BTreeSet<String>) -> Self {
        let now = instant(setup.clock.as_ref());
        let mut problem = None;
        let mut unread = false;
        let saved = match setup.file.as_deref().map(store::load::<Saved>) {
            None | Some(Loaded::Missing) => Saved::default(),
            Some(Loaded::Ready(saved)) => saved,
            Some(Loaded::Restored(saved)) => {
                problem = Some(Problem::Restored);
                saved
            }
            Some(Loaded::Damaged) => {
                problem = Some(Problem::Lost);
                Saved::default()
            }
            Some(Loaded::Unreadable(_)) => {
                problem = Some(Problem::Unreadable);
                unread = true;
                Saved::default()
            }
        };
        let mut core = Core::load(saved, now);
        if !unread {
            disabled.retain(|owner| core.holds(owner));
        }
        for owner in &disabled {
            core.release(owner);
        }
        let state = State {
            core,
            unread,
            released: disabled,
            dirty: false,
            problem,
            running: false,
            poked: false,
            stopped: false,
        };
        let inner = Arc::new(Inner {
            state: Mutex::new(state),
            wake: Condvar::new(),
            delivering: Mutex::new(()),
            setup,
        });
        let timer = Self { inner };
        timer.inner.rouse(&mut timer.inner.lock());
        timer
    }

    pub fn now(&self) -> Now {
        let now = instant(self.inner.setup.clock.as_ref());
        Now {
            unix_ms: now.wall,
            utc_offset_minutes: now.offset,
        }
    }

    pub fn problem(&self) -> Option<Problem> {
        self.inner.lock().problem
    }

    pub fn at(&self, owner: &str, at: At) -> Result<()> {
        let _turn = self.inner.turn();
        self.inner.tick();
        let id = at.id.clone();
        let replaced = self.inner.change(|core, _| core.at(owner, at))?;
        self.dismiss_if(replaced, owner, &id);
        Ok(())
    }

    pub fn after(&self, owner: &str, after: After) -> Result<()> {
        let _turn = self.inner.turn();
        self.inner.tick();
        let id = after.id.clone();
        let replaced = self
            .inner
            .change(|core, now| core.after(owner, after, now))?;
        self.dismiss_if(replaced, owner, &id);
        Ok(())
    }

    pub fn ensure(&self, owner: &str, after: After) -> Result<bool> {
        let _turn = self.inner.turn();
        self.inner.tick();
        self.inner
            .change(|core, now| core.ensure(owner, after, now))
    }

    pub fn every(&self, owner: &str, every: Every) -> Result<()> {
        let _turn = self.inner.turn();
        self.inner.tick();
        {
            let mut state = self.inner.lock();
            if !state.unread && !state.core.persistent(owner, &every.id) {
                let now = instant(self.inner.setup.clock.as_ref());
                state.core.every(owner, every, now)?;
                self.inner.rouse(&mut state);
                return Ok(());
            }
        }
        let id = every.id.clone();
        let replaced = self.inner.change(|core, now| core.every(owner, every, now))?;
        self.dismiss_if(replaced, owner, &id);
        Ok(())
    }

    pub fn cancel(&self, owner: &str, cancel: &Cancel) -> Result<bool> {
        let _turn = self.inner.turn();
        let removed = self
            .inner
            .change(|core, _| core.cancel(owner, &cancel.id))?;
        self.dismiss_if(removed, owner, &cancel.id);
        Ok(removed)
    }

    pub fn snooze(&self, owner: &str, id: &str, millis: u64) -> Result<()> {
        let _turn = self.inner.turn();
        self.inner
            .change(|core, now| core.snooze(owner, id, millis, now))?;
        self.inner.setup.due.dismiss(owner, id);
        self.inner.deliver();
        Ok(())
    }

    pub fn acted(&self, owner: &str, id: &str, action: &str) -> Result<()> {
        let _turn = self.inner.turn();
        self.inner.change(|core, _| core.acted(owner, id, action))?;
        self.inner.setup.due.dismiss(owner, id);
        self.inner.deliver();
        Ok(())
    }

    pub fn resume(&self) {
        let _turn = self.inner.turn();
        self.inner.deliver();
    }

    pub fn release(&self, owner: &str) -> Result<()> {
        let _turn = self.inner.turn();
        let ringing = {
            let mut state = self.inner.lock();
            if !state.unread && !state.core.holds(owner) && !state.released.contains(owner) {
                return Ok(());
            }
            state.released.insert(owner.to_owned());
            state.core.release(owner)
        };
        for id in ringing {
            self.inner.setup.due.dismiss(owner, &id);
        }
        let now = instant(self.inner.setup.clock.as_ref());
        let mut state = self.inner.lock();
        let result = self.inner.reread(&mut state, now)
            .and_then(|()| self.inner.save(&mut state));
        self.inner.rouse(&mut state);
        result
    }

    pub fn poke(&self) {
        self.inner.poke();
    }

    pub fn step(&self) -> Option<Duration> {
        self.inner.step()
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().running
    }

    fn dismiss_if(&self, yes: bool, owner: &str, id: &str) {
        if yes {
            self.inner.setup.due.dismiss(owner, id);
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.inner.lock().stopped = true;
        self.inner.wake.notify_all();
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.delivering.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<R>(
        self: &Arc<Self>,
        edit: impl FnOnce(&mut Core, Instant) -> Result<R>,
    ) -> Result<R> {
        let now = instant(self.setup.clock.as_ref());
        let mut state = self.lock();
        self.reread(&mut state, now)?;
        let before = state.core.clone();
        let answer = edit(&mut state.core, now)?;
        if let Err(error) = self.save(&mut state) {
            state.core = before;
            return Err(error);
        }
        self.rouse(&mut state);
        Ok(answer)
    }

    fn reread(&self, state: &mut State, now: Instant) -> Result<()> {
        if !state.unread {
            return Ok(());
        }
        match self.setup.file.as_deref().map(store::load::<Saved>) {
            Some(Loaded::Ready(saved) | Loaded::Restored(saved)) => state.core.absorb(saved, now),
            Some(Loaded::Unreadable(error)) => return Err(error),
            _ => {}
        }
        for owner in &state.released {
            state.core.release(owner);
        }
        state.unread = false;
        state.problem = None;
        Ok(())
    }

    fn save(&self, state: &mut State) -> Result<()> {
        if let Some(file) = &self.setup.file {
            store::save(file, &state.core.save())?;
        }
        state.released.clear();
        state.dirty = false;
        Ok(())
    }

    fn rouse(self: &Arc<Self>, state: &mut State) {
        state.poked = true;
        if self.setup.threaded && !state.running && !state.idle() {
            let inner = Arc::clone(self);
            let started = thread::Builder::new()
                .name("fuyu-timer".into())
                .spawn(move || run(&inner));
            state.running = started.is_ok();
        }
        self.wake.notify_all();
    }

    fn poke(&self) {
        self.lock().poked = true;
        self.wake.notify_all();
    }

    fn step(self: &Arc<Self>) -> Option<Duration> {
        let _turn = self.turn();
        self.tick()
    }

    fn tick(self: &Arc<Self>) -> Option<Duration> {
        let now = instant(self.setup.clock.as_ref());
        let (step, offers) = {
            let mut state = self.lock();
            if state.stopped {
                return None;
            }
            if self.reread(&mut state, now).is_err() {
                return Some(BLIND_CAP);
            }
            let step = state.core.step(now);
            state.dirty |= step.save;
            let offers = if state.needs_save() && self.save(&mut state).is_err() {
                Vec::new()
            } else {
                state.core.presentations(self)
            };
            (step, offers)
        };
        for (owner, id) in step.expired {
            self.setup.due.dismiss(&owner, &id);
        }
        if !step.clock_changed.is_empty() {
            let body = Now {
                unix_ms: now.wall,
                utc_offset_minutes: now.offset,
            };
            if let Ok(body) = serde_json::to_value(body) {
                for owner in &step.clock_changed {
                    self.setup
                        .events
                        .emit(owner, SERVICE, event::CLOCK, body.clone());
                }
            }
        }
        for (owner, due, notice, ticket) in offers {
            self.setup.due.present(&owner, &due, &notice, ticket);
        }
        for (owner, due) in step.repeats {
            if let Ok(body) = serde_json::to_value(due) {
                self.setup.events.emit(&owner, SERVICE, event::DUE, body);
            }
        }
        self.deliver();
        let wait = step.wait_ms.map(|ms| Duration::from_millis(ms.unsigned_abs()));
        let state = self.lock();
        if state.needs_save() || state.core.pending() {
            Some(wait.map_or(BLIND_CAP, |wait| wait.min(BLIND_CAP)))
        } else {
            wait
        }
    }

    fn deliver(self: &Arc<Self>) {
        let waiting: Vec<_> = {
            let mut state = self.lock();
            if state.dirty || state.unread {
                return;
            }
            state.core.waiting.iter_mut().filter_map(|item| {
                if item.sending.strong_count() != 0 {
                    return None;
                }
                let ticket = Arc::new(());
                item.sending = Arc::downgrade(&ticket);
                Some((item.clone(), ticket))
            }).collect()
        };
        let mut refused = BTreeSet::new();
        for (item, ticket) in waiting {
            let stream = (item.owner.clone(), item.event.clone());
            if refused.contains(&stream) {
                continue;
            }
            let inner = Arc::downgrade(self);
            let done = Arc::new(move || {
                if let Some(inner) = inner.upgrade() {
                    inner.confirm(&ticket);
                }
            });
            if !self.setup.events.emit_confirmed(&item.owner, SERVICE, &item.event, item.body, done) {
                refused.insert(stream);
            }
        }
        let mut state = self.lock();
        if state.core.confirm() {
            self.save_or_retry(&mut state);
        }
    }

    fn confirm(self: &Arc<Self>, ticket: &Arc<()>) {
        let mut state = self.lock();
        let sent = Arc::downgrade(ticket);
        if let Some(at) = state.core.waiting.iter().position(|item| item.sending.ptr_eq(&sent)) {
            state.core.waiting.remove(at);
            state.core.confirm();
            self.save_or_retry(&mut state);
        }
    }

    fn save_or_retry(self: &Arc<Self>, state: &mut State) {
        if state.unread || self.save(state).is_err() {
            state.dirty = true;
            self.rouse(state);
        }
    }
}

fn instant(clock: &dyn Clock) -> Instant {
    Instant {
        wall: clock.wall_ms(),
        steady: clock.steady_ms(),
        offset: clock.utc_offset_minutes(),
    }
}

fn run(inner: &Arc<Inner>) {
    let watch = watch(inner);
    let cap = if watch.is_empty() {
        BLIND_CAP
    } else {
        PATIENT_CAP
    };
    loop {
        let wait = inner.step().map_or(cap, |wait| wait.min(cap));
        let mut state = inner.lock();
        if state.stopped || state.idle() {
            state.running = false;
            break;
        }
        if !state.poked {
            state = inner
                .wake
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        state.poked = false;
    }
    drop(watch);
}

#[cfg(windows)]
fn watch(inner: &Arc<Inner>) -> Vec<crate::subscription::Subscription> {
    use windows::Win32::UI::WindowsAndMessaging::{
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, WM_POWERBROADCAST, WM_TIMECHANGE,
    };

    use std::sync::Weak;

    let Some(window) = inner
        .setup
        .messages
        .as_ref()
        .and_then(|messages| messages.open().ok())
    else {
        return Vec::new();
    };
    let poke = |inner: Weak<Inner>| {
        move || {
            if let Some(inner) = inner.upgrade() {
                inner.poke();
            }
        }
    };
    let on_time = poke(Arc::downgrade(inner));
    let on_power = poke(Arc::downgrade(inner));
    vec![
        window.listen(WM_TIMECHANGE, move |_| {
            on_time();
            None
        }),
        window.listen(WM_POWERBROADCAST, move |message| {
            let kind = u32::try_from(message.wparam.0).unwrap_or(0);
            if kind == PBT_APMRESUMEAUTOMATIC || kind == PBT_APMRESUMESUSPEND {
                on_power();
            }
            None
        }),
    ]
}

#[cfg(target_os = "macos")]
fn watch(inner: &Arc<Inner>) -> Vec<crate::subscription::Subscription> {
    mac::watch(inner)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn watch(_: &Arc<Inner>) -> Vec<crate::subscription::Subscription> {
    Vec::new()
}

#[cfg(test)]
mod tests;
