use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use app_kit::badge::Keys;
use app_shell_ui::CardKeyTarget;
use app_system_input::hotkey::{Accelerator, Hotkeys, Press};
use futures::{channel::{mpsc::UnboundedSender, oneshot}, future::select};
use fuyu_system_input::hotkey::Unregister;
use gpui::App;

use crate::app::Event;

#[cfg(test)]
mod tests;

const OWNER: &str = "fuyu cards";
const RELEASE_WAIT: Duration = Duration::from_secs(2);

pub struct CardKeys {
    events: UnboundedSender<Event>,
    hotkeys: OnceLock<Arc<Hotkeys>>,
    released: OnceLock<Arc<dyn Fn() + Send + Sync>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    wanted: Vec<(Accelerator, CardKeyTarget)>,
    held: HashMap<Accelerator, Registration>,
    releasing: HashSet<Accelerator>,
    down: HashSet<Accelerator>,
    dirty: bool,
    working: bool,
}

struct Registration {
    token: Arc<()>,
    target: Option<CardKeyTarget>,
    ready: Option<Instant>,
    release: Option<oneshot::Sender<()>>,
}

pub fn registered(key: &str) -> String {
    Keys::system_wide(key).accelerator().unwrap_or_else(|| key.to_owned())
}

impl CardKeys {
    pub fn new(events: UnboundedSender<Event>) -> Self {
        Self { events, hotkeys: OnceLock::new(), released: OnceLock::new(), state: Mutex::default() }
    }

    pub fn on_release(&self, notify: impl Fn() + Send + Sync + 'static) {
        drop(self.released.set(Arc::new(notify)));
    }

    pub fn holds(&self, shortcut: &str) -> bool {
        let Some(key) = Accelerator::parse(&registered(shortcut)) else { return false };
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
        let mut wanted = Vec::new();
        let mut conflicts = HashSet::new();
        for target in targets {
            let Some(key) = Accelerator::parse(&registered(target.key())) else { continue };
            if let Some((_, first)) = wanted.iter().find(|(other, _)| *other == key) {
                if first != target {
                    conflicts.insert(key);
                }
            } else {
                wanted.push((key, target.clone()));
            }
        }
        wanted.retain(|(key, _)| !conflicts.contains(key));

        let mut waits = Vec::new();
        {
            let mut state = self.state();
            let State { held, down, .. } = &mut *state;
            for (&key, slot) in held {
                let Some(previous) = &slot.target else { continue };
                let next = wanted.iter().find(|(other, _)| *other == key);
                if let Some((_, target)) = next {
                    if target == previous {
                        continue;
                    }
                    if slot.ready.is_some() {
                        slot.target = Some(target.clone());
                        slot.ready = Some(Instant::now());
                        continue;
                    }
                }
                slot.target = None;
                if down.contains(&key) {
                    let (send, released) = oneshot::channel();
                    slot.release = Some(send);
                    waits.push((key, Arc::clone(&slot.token), released));
                }
            }
            state.wanted = wanted;
            state.dirty = true;
        }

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

    fn retire(self: &Arc<Self>, key: Accelerator, token: &Arc<()>) {
        let mut state = self.state();
        let Some(slot) = state.held.get_mut(&key).filter(|slot| Arc::ptr_eq(&slot.token, token)) else { return };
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
            state.releasing.extend(obsolete.iter().copied());
            drop(state);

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
        let token = Arc::new(());
        {
            let mut state = self.state();
            if !state.wanted.iter().any(|(_, wanted)| wanted == &target) {
                return;
            }
            state.held.insert(key, Registration {
                token: Arc::clone(&token), target: Some(target), ready: None, release: None,
            });
        }
        let keys = Arc::downgrade(self);
        let on = Arc::new(move |press| {
            let at = Instant::now();
            if let Some(keys) = keys.upgrade() {
                keys.edge(key, &token, press, at);
            }
        });
        let label = key.label();
        let bound = hotkeys.bind_edges(OWNER, &label, on);
        let mut state = self.state();
        if let Err(error) = bound {
            let failed = state.held.remove(&key);
            drop(state);
            drop(failed);
            log::info!("{label} does not answer the card: {}", error.message);
        } else if let Some(slot) = state.held.get_mut(&key) {
            slot.ready = Some(Instant::now());
        }
    }

    fn edge(&self, key: Accelerator, token: &Arc<()>, press: Press, at: Instant) {
        let mut state = self.state();
        let State { held, down, .. } = &mut *state;
        let Some(slot) = held.get_mut(&key).filter(|slot| Arc::ptr_eq(&slot.token, token)) else { return };
        match press {
            Press::Up => {
                down.remove(&key);
                let release = slot.release.take();
                drop(state);
                if let Some(release) = release {
                    _ = release.send(());
                }
            }
            Press::Down => {
                let Some(target) = &slot.target else { return };
                if !down.insert(key) || slot.ready.is_none_or(|start| at <= start) {
                    return;
                }
                let hit = Event::CardKey(target.clone(), at);
                drop(state);
                drop(self.events.unbounded_send(hit));
            }
        }
    }
}
