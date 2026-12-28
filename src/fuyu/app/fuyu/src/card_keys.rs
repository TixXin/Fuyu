use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use app_kit::badge::Keys;
use app_shell_ui::{CardKeyChanges, CardKeyStatus, CardKeyTarget};
use app_system_input::hotkey::{Accelerator, Hotkeys, Press};
use futures::{channel::{mpsc::UnboundedSender, oneshot}, future::select, stream};
use fuyu_system_input::hotkey::Unregister;
use gpui::App;
use tokio::sync::watch;

use crate::app::Event;

#[cfg(test)]
mod tests;

const OWNER: &str = "fuyu cards";
const RELEASE_WAIT: Duration = Duration::from_secs(2);

pub struct CardKeys {
    events: UnboundedSender<Event>,
    hotkeys: OnceLock<Arc<Hotkeys>>,
    released: OnceLock<Arc<dyn Fn() + Send + Sync>>,
    changes: watch::Sender<()>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    wanted: Vec<(Accelerator, CardKeyTarget)>,
    statuses: HashMap<CardKeyTarget, CardKeyStatus>,
    held: HashMap<Accelerator, Registration>,
    releasing: HashSet<Accelerator>,
    down: HashMap<Accelerator, Instant>,
    dirty: bool,
    working: bool,
}

impl State {
    fn set_status(&mut self, target: &CardKeyTarget, status: CardKeyStatus) -> bool {
        let Some(current) = self.statuses.get_mut(target) else { return false };
        std::mem::replace(current, status) != status
    }

    fn island_status(&self, key: Accelerator, target: &CardKeyTarget) -> Option<CardKeyStatus> {
        let status = *self.statuses.get(target)?;
        if status != CardKeyStatus::Registered {
            return Some(status);
        }
        let slot = self.held.get(&key).filter(|slot| slot.target.as_ref() == Some(target))?;
        if slot.ready.is_none() || slot.waiting_for_release(self.down.get(&key).copied()) {
            return Some(CardKeyStatus::Pending);
        }
        Some(status)
    }
}

#[derive(Default)]
struct Listener {
    pending: Mutex<Vec<(Press, Instant)>>,
}

impl Listener {
    fn pending(&self) -> MutexGuard<'_, Vec<(Press, Instant)>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn observe(&self, press: Press) {
        let mut pending = self.pending();
        pending.push((press, Instant::now()));
    }
}

struct Registration {
    token: Arc<Listener>,
    target: Option<CardKeyTarget>,
    ready: Option<Instant>,
    release: Option<oneshot::Sender<()>>,
}

impl Registration {
    fn waiting_for_release(&self, down: Option<Instant>) -> bool {
        self.target.is_some() && matches!((down, self.ready), (Some(at), Some(start)) if at <= start)
    }

    fn handover(&self, key: Accelerator, down: &mut HashMap<Accelerator, Instant>) -> Instant {
        self.drain(key, down, |_, _| {})
    }

    fn drain(
        &self,
        key: Accelerator,
        down: &mut HashMap<Accelerator, Instant>,
        mut hit: impl FnMut(&CardKeyTarget, Instant),
    ) -> Instant {
        let (through, pending) = {
            let mut pending = self.token.pending();
            (Instant::now(), std::mem::take(&mut *pending))
        };
        let detached = self.target.is_none() && self.ready.is_some();
        for (press, at) in pending {
            if detached && (self.release.is_none() || press == Press::Down) {
                continue;
            }
            match press {
                Press::Up => {
                    down.remove(&key);
                }
                Press::Down => {
                    let Entry::Vacant(first) = down.entry(key) else { continue };
                    first.insert(at);
                    if let (Some(target), Some(start)) = (&self.target, self.ready) && at > start {
                        hit(target, at);
                    }
                }
            }
        }
        through
    }

    fn released(&mut self, down: Option<Instant>) -> Option<oneshot::Sender<()>> {
        if down.is_none() { self.release.take() } else { None }
    }
}

pub fn registered(key: &str) -> String {
    Keys::system_wide(key).accelerator().unwrap_or_else(|| key.to_owned())
}

fn accelerator(key: &str) -> Option<Accelerator> {
    Accelerator::parse(&registered(key))
}

impl CardKeys {
    pub fn new(events: UnboundedSender<Event>) -> Self {
        Self {
            events, hotkeys: OnceLock::new(), released: OnceLock::new(),
            changes: watch::channel(()).0, state: Mutex::default(),
        }
    }

    pub fn status(&self, target: &CardKeyTarget) -> Option<CardKeyStatus> {
        self.state().statuses.get(target).copied()
    }

    pub fn island_status(&self, target: &CardKeyTarget) -> Option<CardKeyStatus> {
        let Some(key) = accelerator(target.key()) else { return self.status(target) };
        self.state().island_status(key, target)
    }

    pub fn changes(&self) -> CardKeyChanges {
        Box::pin(stream::unfold(self.changes.subscribe(), |mut changes| async move {
            changes.changed().await.ok()?;
            Some(((), changes))
        }))
    }

    fn notify(&self, changed: bool) {
        if changed {
            self.changes.send_replace(());
        }
    }

    pub fn on_release(&self, notify: impl Fn() + Send + Sync + 'static) {
        drop(self.released.set(Arc::new(notify)));
    }

    pub fn holds(&self, shortcut: &str) -> bool {
        let Some(key) = accelerator(shortcut) else { return false };
        let state = self.state();
        state.held.contains_key(&key) || state.releasing.contains(&key)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn held_by(self: &Arc<Self>, hotkeys: Arc<Hotkeys>) {
        drop(self.hotkeys.set(hotkeys));
        self.hold();
    }

    pub fn publish(self: &Arc<Self>, targets: &[CardKeyTarget], cx: &App) {
        let mut wanted: Vec<(Accelerator, CardKeyTarget)> = Vec::new();
        let mut statuses = HashMap::new();
        for target in targets {
            if statuses.contains_key(target) {
                continue;
            }
            let Some(key) = accelerator(target.key()) else {
                statuses.insert(target.clone(), CardKeyStatus::Invalid);
                continue;
            };
            if let Some((_, first)) = wanted.iter().find(|(other, _)| *other == key) {
                statuses.insert(first.clone(), CardKeyStatus::Conflict);
                statuses.insert(target.clone(), CardKeyStatus::Conflict);
            } else {
                statuses.insert(target.clone(), CardKeyStatus::Pending);
                wanted.push((key, target.clone()));
            }
        }
        wanted.retain(|(_, target)| statuses[target] != CardKeyStatus::Conflict);

        let mut waits = Vec::new();
        let changed = {
            let mut state = self.state();
            if self.hotkeys.get().is_none() {
                for (_, target) in &wanted {
                    statuses.insert(target.clone(), CardKeyStatus::Unavailable);
                }
            }
            let State { held, down, .. } = &mut *state;
            for (&key, slot) in held {
                let Some(previous) = &slot.target else { continue };
                let next = wanted.iter().find(|(other, _)| *other == key).map(|(_, target)| target);
                if next == Some(previous) {
                    if slot.ready.is_some() {
                        statuses.insert(previous.clone(), CardKeyStatus::Registered);
                    }
                    continue;
                }
                let through = slot.handover(key, down);
                if let Some(target) = next && slot.ready.is_some() {
                    slot.target = Some(target.clone());
                    slot.ready = Some(through);
                    statuses.insert(target.clone(), CardKeyStatus::Registered);
                    continue;
                }
                slot.target = None;
                if down.contains_key(&key) {
                    let (send, released) = oneshot::channel();
                    slot.release = Some(send);
                    waits.push((key, Arc::clone(&slot.token), released));
                }
            }
            state.wanted = wanted;
            state.dirty = true;
            let changed = state.statuses != statuses;
            state.statuses = statuses;
            changed
        };
        self.notify(changed);

        for (key, token, released) in waits {
            let keys = Arc::clone(self);
            let timeout = cx.background_executor().timer(RELEASE_WAIT);
            cx.background_executor().spawn(async move {
                drop(select(released, timeout).await);
                keys.retire(key, &token);
            }).detach();
        }
        let keys = Arc::clone(self);
        cx.background_executor().spawn(async move { keys.hold() }).detach();
    }

    fn retire(self: &Arc<Self>, key: Accelerator, token: &Arc<Listener>) {
        let mut state = self.state();
        let State { held, down, .. } = &mut *state;
        let Some(slot) = held.get_mut(&key).filter(|slot| Arc::ptr_eq(&slot.token, token)) else { return };
        slot.handover(key, down);
        let release = slot.release.take();
        state.dirty = true;
        drop(state);
        drop(release);
        self.hold();
    }

    fn hold(self: &Arc<Self>) {
        let Some(hotkeys) = self.hotkeys.get() else { return };
        let mut state = self.state();
        if state.working {
            return;
        }
        state.working = true;
        let mut freed = false;
        while state.dirty {
            state.dirty = false;
            let mut obsolete = Vec::new();
            state.held.retain(|&key, slot| {
                if slot.target.is_some() || slot.release.is_some() {
                    return true;
                }
                obsolete.push(key);
                false
            });
            let missing: Vec<_> = state.wanted.iter()
                .filter(|(key, _)| !state.held.contains_key(key))
                .cloned().collect();
            let mut changed = false;
            for (_, target) in &missing {
                changed |= state.set_status(target, CardKeyStatus::Pending);
            }
            state.releasing.extend(obsolete.iter().copied());
            drop(state);
            self.notify(changed);

            if !obsolete.is_empty() {
                freed = true;
            }
            for key in &obsolete {
                drop(hotkeys.unregister(OWNER, Unregister::new(key.label())));
            }
            if !obsolete.is_empty() {
                let mut state = self.state();
                for key in obsolete {
                    state.releasing.remove(&key);
                }
            }
            for (key, target) in missing {
                self.bind(hotkeys, key, target);
            }
            state = self.state();
        }
        state.working = false;
        drop(state);
        if freed && let Some(notify) = self.released.get() {
            notify();
        }
    }

    fn bind(self: &Arc<Self>, hotkeys: &Hotkeys, key: Accelerator, target: CardKeyTarget) {
        let token = Arc::new(Listener::default());
        {
            let mut state = self.state();
            if !state.wanted.iter().any(|(_, wanted)| wanted == &target) {
                return;
            }
            state.held.insert(key, Registration {
                token: Arc::clone(&token), target: Some(target.clone()), ready: None, release: None,
            });
        }
        let keys = Arc::downgrade(self);
        let listener = Arc::downgrade(&token);
        let on = Arc::new(move |press| {
            let Some(listener) = listener.upgrade() else { return };
            listener.observe(press);
            if let Some(keys) = keys.upgrade() {
                keys.deliver(key, &listener);
            }
        });
        let label = key.label();
        let bound = hotkeys.bind_edges(OWNER, &label, on);
        let mut state = self.state();
        let before = state.island_status(key, &target);
        let State { held, down, .. } = &mut *state;
        let Some(slot) = held.get_mut(&key).filter(|slot| Arc::ptr_eq(&slot.token, &token)) else { return };
        let current = slot.target.as_ref() == Some(&target);
        let through = slot.handover(key, down);
        let release = slot.released(down.get(&key).copied());
        let (status, failed) = if bound.is_ok() {
            slot.ready = Some(through);
            (CardKeyStatus::Registered, None)
        } else {
            (CardKeyStatus::Unavailable, held.remove(&key))
        };
        let changed = current && state.set_status(&target, status)
            && state.island_status(key, &target) != before;
        drop(state);
        if let Some(release) = release {
            _ = release.send(());
        }
        drop(failed);
        self.notify(changed);
        if let Err(error) = bound {
            log::info!("{label} does not answer the card: {}", error.message);
        }
    }

    fn deliver(&self, key: Accelerator, token: &Arc<Listener>) {
        let mut state = self.state();
        let State { held, down, .. } = &mut *state;
        let Some(slot) = held.get_mut(&key).filter(|slot| Arc::ptr_eq(&slot.token, token)) else { return };
        let waiting = slot.waiting_for_release(down.get(&key).copied());
        let mut hits = Vec::new();
        slot.drain(key, down, |target, at| hits.push(Event::CardKey(target.clone(), at)));
        let after = down.get(&key).copied();
        let changed = waiting != slot.waiting_for_release(after);
        let release = slot.released(after);
        drop(state);
        self.notify(changed);
        if let Some(release) = release {
            _ = release.send(());
        }
        for hit in hits {
            drop(self.events.unbounded_send(hit));
        }
    }
}
