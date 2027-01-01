use std::sync::{Arc, Weak};

use app_kernel::{PagePress, Kernel, PluginState};
use app_render::Event;
use fuyu_api::{Point, UserAct};
use fuyu_view::Action;
use gpui::{App, EntityId};
use tokio::time::Instant;

use super::{At, Bridge, Msg};
use crate::plugins::failed::AGAIN;

#[cfg(test)]
mod tests;

enum Route {
    Plugin(Box<dyn Fn(UserAct, String, Instant) -> bool + Send + Sync>),
    Retry,
}

pub(in crate::plugins) struct Installed {
    source: EntityId,
    kernel: Weak<Kernel>,
    owner: Arc<PluginState>,
    route: Route,
}

pub(in crate::plugins) struct Input {
    at: At,
    installed: Weak<Installed>,
    pressed: Instant,
    act: UserAct,
    seal: String,
}

pub(in crate::plugins) fn handles(at: &At, event: &Event) -> bool {
    matches!(at.surface.point, Point::Window | Point::Widget) && matches!(event, Event::Act(_) | Event::Press { .. })
}

impl Installed {
    fn same_page(&self, kernel: &Arc<Kernel>, source: EntityId, failed: bool) -> bool {
        self.source == source && self.kernel.ptr_eq(&Arc::downgrade(kernel))
            && matches!(self.route, Route::Retry) == failed
    }
}

impl Bridge {
    pub(in crate::plugins) fn installed_page(
        &self, at: &At, source: EntityId, owner: Option<Arc<PluginState>>, failed: bool, desktop: Option<EntityId>,
    ) {
        let mut refresh = self.refresh.borrow_mut();
        let input = owner.as_ref().and_then(|owner| {
            let kernel = self.kernel()?;
            if let Some(old) = refresh.page_input(at)
                && old.same_page(&kernel, source, failed)
                && old.owner.since == owner.since && old.owner.same_package(owner) == Some(true)
            {
                return Some(old.clone());
            }
            let route = if failed {
                Route::Retry
            } else {
                Route::Plugin(Box::new(kernel.bind_page_press(&at.plugin, owner, at.surface.clone())?))
            };
            Some(Arc::new(Installed { source, kernel: Arc::downgrade(&kernel), owner: owner.clone(), route }))
        });
        if failed {
            self.failed.borrow_mut().insert(at.clone());
        } else {
            self.failed.borrow_mut().remove(at);
        }
        refresh.installed_tree(at, source, owner.filter(|_| !failed), input, desktop, || self.desktop_instance(at));
    }

    fn current_page(&self, at: &At, source: EntityId) -> Option<Arc<Installed>> {
        if self.recovery.closed() || !self.active(at) || self.face(at)?.0.entity_id() != source {
            return None;
        }
        let installed = self.refresh.borrow().page_input(at)?.clone();
        installed.same_page(&self.kernel()?, source, self.failed.borrow().contains(at)).then_some(installed)
    }

    pub(in crate::plugins) fn tell_page_action(&self, at: &At, source: EntityId, event: Event) {
        let pressed = Instant::now();
        let Some(installed) = self.current_page(at, source) else { return };
        let (act, seal) = match event {
            Event::Act(act) => (act, String::new()),
            Event::Press { act, seal } => (act, seal),
            _ => return,
        };
        let input = Input { at: at.clone(), installed: Arc::downgrade(&installed), pressed, act, seal };
        drop(self.inbox.unbounded_send(Msg::PageAct(input)));
    }

    pub(in crate::plugins) fn receive_page(&self, input: Input, cx: &mut App) {
        let Input { at, installed, pressed, act, seal } = input;
        let Some(installed) = installed.upgrade() else { return };
        if self.current_page(&at, installed.source).is_none_or(|current| !Arc::ptr_eq(&current, &installed)) {
            return;
        }
        match &installed.route {
            Route::Plugin(send) => { send(act, seal, pressed); }
            Route::Retry if act.action == Action::of(&AGAIN) && seal.is_empty()
                && act.list.is_none() && act.row.is_none() && act.value.is_none() =>
            {
                self.retry_page(at, &installed.owner, cx);
            }
            Route::Retry => {}
        }
    }
}

pub(in crate::plugins) enum Origin {
    Placeholder,
    Installed(PagePress),
}

pub(super) fn guarded(at: &At, event: &Event) -> bool {
    matches!(event, Event::Act(_) | Event::Press { .. })
        && matches!(at.surface.point, Point::IslandPage)
}

impl Bridge {
    pub(super) fn press_origin(&self, at: &At, source: EntityId) -> Option<Origin> {
        if self.failed.try_borrow().ok()?.contains(at) {
            return Some(Origin::Placeholder);
        }
        let refresh = self.refresh.try_borrow().ok()?;
        let owner = refresh.shown_owner(at, source)?;
        self.kernel()?.page_press(&at.plugin, owner).map(Origin::Installed)
    }

    pub(in crate::plugins) fn page_pressed(&self, at: At, source: EntityId, origin: Option<Origin>, event: Event) {
        let Some(origin) = origin else { return };
        if self.face(&at).is_none_or(|(view, _)| view.entity_id() != source) {
            return;
        }
        let (act, seal) = match event {
            Event::Act(act) => (act, String::new()),
            Event::Press { act, seal } => (act, seal),
            _ => return,
        };
        match origin {
            Origin::Placeholder => {
                self.retry_failed(&at, &act.action);
            }
            Origin::Installed(press) => {
                if let Some(kernel) = self.kernel() {
                    kernel.press_page(&at.plugin, &press, at.surface, act, seal);
                }
            }
        }
    }
}
