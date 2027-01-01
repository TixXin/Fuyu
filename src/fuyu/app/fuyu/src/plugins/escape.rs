use std::{collections::HashMap, rc::Rc, sync::{Arc, Weak}};

use app_kernel::{AnswerOutcome, Kernel, PluginState, WindowIdentity};
use fuyu_api::Point;
use fuyu_view::{Action, Node};
use gpui::{AnyWindowHandle, EntityId, Window};
use tokio::time::Instant;

use super::bridge::{At, Bridge};

#[cfg(test)]
mod tests;

type Post = Box<dyn Fn(&Action, Instant) -> Result<(), AnswerOutcome>>;

pub(super) struct Drawing {
    owner: Arc<PluginState>,
    window: AnyWindowHandle,
    escaped: u64,
    action: Option<Action>,
}

struct Installed {
    kernel: Weak<Kernel>,
    owner: Arc<PluginState>,
    source: EntityId,
    window: AnyWindowHandle,
    _lifetime: Option<WindowIdentity>,
    action: Option<Rc<Action>>,
    post: Post,
}

#[derive(Default)]
pub(super) struct Escapes(HashMap<At, Installed>);

impl Escapes {
    pub(super) fn get(&self, at: &At) -> Option<&Action> {
        self.0.get(at)?.action.as_deref()
    }

    pub(super) fn stop(&mut self, plugin: &str) {
        self.0.retain(|at, _| &*at.plugin != plugin);
    }
}

impl Installed {
    fn current(&self, bridge: &Bridge, at: &At) -> bool {
        !bridge.recovery.closed() && bridge.active(at) && !bridge.failed.borrow().contains(at)
            && bridge.kernel().is_some_and(|kernel| self.kernel.ptr_eq(&Arc::downgrade(&kernel)))
            && bridge.element(at).is_some_and(|page| page.entity_id() == self.source)
            && match at.surface.point {
                Point::IslandPage => bridge.owners.borrow().get(at) == Some(&self.window),
                Point::Window => bridge.popups.borrow().contains_key(at) && !bridge.is_web_window(at),
                _ => false,
            }
    }
}

impl Bridge {
    pub(super) fn prepare_escape(
        &self, at: &At, tree: &Node, window: &Window, escaped: u64, owner: &Arc<PluginState>,
    ) -> Option<Drawing> {
        if !matches!(at.surface.point, Point::IslandPage | Point::Window) { return None; }
        Some(Drawing {
            owner: owner.clone(), window: window.window_handle(), escaped, action: tree.escape().cloned(),
        })
    }

    pub(super) fn install_escape(&self, at: &At, source: EntityId, drawing: Option<Drawing>) {
        let Some(drawing) = drawing else { return };
        if drawing.escaped != self.escaped(at) {
            return;
        }
        let Some(action) = drawing.action else { return self.escape_forgotten(at) };
        let Some(kernel) = self.kernel() else { return self.escape_forgotten(at) };
        if !self.active(at) || self.recovery.closed() || self.failed.borrow().contains(at) {
            return self.escape_forgotten(at);
        }
        let mut escapes = self.escapes.borrow_mut();
        let unchanged = escapes.get(at) == Some(&action);
        if let Some(old) = escapes.0.get_mut(at)
            && old.source == source && old.window == drawing.window
            && old.kernel.ptr_eq(&Arc::downgrade(&kernel))
            && old.owner.since == drawing.owner.since && old.owner.same_package(&drawing.owner) == Some(true)
        {
            if !unchanged {
                old.action = Some(Rc::new(action));
            }
            return;
        }
        escapes.0.remove(at);
        let lifetime = (at.surface.point == Point::Window).then(WindowIdentity::new);
        let Some(post) = kernel.bind_escape(
            &at.plugin, &drawing.owner, at.surface.clone(), lifetime.as_ref().map(WindowIdentity::source),
        ) else { return };
        escapes.0.insert(at.clone(), Installed {
            kernel: Arc::downgrade(&kernel), owner: drawing.owner, source, window: drawing.window,
            _lifetime: lifetime, action: Some(Rc::new(action)), post: Box::new(post),
        });
    }

    pub(super) fn escape_forgotten(&self, at: &At) {
        self.escapes.borrow_mut().0.remove(at);
    }

    pub(super) fn escaped(&self, at: &At) -> u64 {
        self.escaped.borrow().get(at).copied().unwrap_or_default()
    }

    pub fn capture_page_escape(&self, page: &str) -> Option<impl FnOnce() -> bool + use<>> {
        self.capture_escape(&At::of(Point::IslandPage, page)?)
    }

    fn capture_escape(&self, at: &At) -> Option<impl FnOnce() -> bool + use<>> {
        let pressed = Instant::now();
        let escapes = self.escapes.borrow();
        let installed = escapes.0.get(at)?;
        if !installed.current(self, at) { return None; }
        let action = Rc::downgrade(installed.action.as_ref()?);
        let (bridge, at) = (self.me.clone(), at.clone());
        Some(move || bridge.upgrade().is_some_and(|bridge| bridge.consume_escape(&at, &action, pressed)))
    }

    fn consume_escape(&self, at: &At, action: &std::rc::Weak<Action>, pressed: Instant) -> bool {
        let mut escapes = self.escapes.borrow_mut();
        let Some(installed) = escapes.0.get_mut(at) else { return false };
        let Some(current) = &installed.action else { return false };
        if !action.ptr_eq(&Rc::downgrade(current)) || !installed.current(self, at) {
            return false;
        }
        match (installed.post)(current, pressed) {
            Ok(()) => {}
            Err(AnswerOutcome::NotQueued) => {
                log::warn!("plugins: escape for {} could not be posted, keeping it available", at.name());
                return true;
            }
            Err(_) => return false,
        }
        installed.action = None;
        *self.escaped.borrow_mut().entry(at.clone()).or_default() += 1;
        true
    }

    pub(super) fn takes_escape(&self, at: &At) -> bool {
        self.capture_escape(at).is_some_and(|press| press())
    }
}
