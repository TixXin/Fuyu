use std::sync::{Arc, Weak};

use app_kernel::Kernel;
use app_render::Event;
use app_shell_ui::Island;
use fuyu_api::UserAct;
use fuyu_view::Action;
use gpui::{Context, EntityId, Window};
use tokio::time::Instant;

use super::{At, Bridge, Msg};

enum Route {
    Plugin(Box<dyn Fn(UserAct, String, Instant) -> bool + Send + Sync>),
    Retry(Action),
}

pub(in crate::plugins) struct Installed {
    kernel: Weak<Kernel>,
    source: EntityId,
    revision: u64,
    route: Route,
}

pub(in crate::plugins) struct Input {
    at: At,
    installed: Arc<Installed>,
    pressed: Instant,
    act: UserAct,
    seal: String,
}

impl Bridge {
    pub(in crate::plugins) fn installed_body(
        &self, kernel: &Arc<Kernel>, at: &At, source: EntityId, revision: u64,
        send: Option<impl Fn(UserAct, String, Instant) -> bool + Send + Sync + 'static>, retry: Option<Action>,
    ) {
        let route = match (send, retry) {
            (Some(send), None) => Route::Plugin(Box::new(send)),
            (None, Some(action)) => Route::Retry(action),
            _ => return,
        };
        let installed = Installed { kernel: Arc::downgrade(kernel), source, revision, route };
        self.bodies.borrow_mut().insert(at.clone(), Arc::new(installed));
    }

    fn current_body(&self, at: &At, source: EntityId) -> Option<Arc<Installed>> {
        let installed = self.bodies.borrow().get(at)?.clone();
        if installed.source != source || self.element(at)?.entity_id() != source
            || !self.active(at) || self.pending_banners.borrow().contains_key(at)
            || self.drawn_revision(at) != Some(installed.revision)
            || !installed.kernel.ptr_eq(&Arc::downgrade(&self.kernel()?))
            || self.failed.borrow().contains(at) != matches!(installed.route, Route::Retry(_))
        {
            return None;
        }
        Some(installed)
    }

    pub(super) fn tell_body(&self, at: &At, source: EntityId, event: Event) {
        let pressed = Instant::now();
        let Some(installed) = self.current_body(at, source) else { return };
        let (act, seal) = match event {
            Event::Act(act) => (act, String::new()),
            Event::Press { act, seal } => (act, seal),
            _ => return,
        };
        let input = Input { at: at.clone(), installed, pressed, act, seal };
        drop(self.inbox.unbounded_send(Msg::BannerBody(input)));
    }

    pub(in crate::plugins) fn receive_body(
        &self, input: Input, island: &mut Island, window: &mut Window, cx: &mut Context<Island>,
    ) -> bool {
        let Input { at, installed, pressed, act, seal } = input;
        if self.current_body(&at, installed.source).is_none_or(|current| !Arc::ptr_eq(&current, &installed))
            || island.is_hidden() || !island.desk().banners().shown().is_some_and(|shown| {
                shown.is(&at.plugin, &at.surface.id) && shown.has_view && shown.revision == installed.revision
            })
        {
            return false;
        }
        match &installed.route {
            Route::Plugin(send) => send(act, seal, pressed),
            Route::Retry(action) if *action == act.action && seal.is_empty() => {
                self.banner_placed(&at, Some(installed.revision), island, window, cx);
                self.pending_banners.borrow().get(&at) == Some(&installed.revision)
            }
            Route::Retry(_) => false,
        }
    }
}
