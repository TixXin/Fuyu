use std::{rc::Rc, sync::{Arc, Weak}};

use app_kernel::{Kernel, PluginRecord, PluginState};
use app_shell_native::to_front;
use app_shell_settings::{Desk, FreshSettings, MARKET, Target, widget_target::CheckedVisit};
use gpui::{App, Context, Window, WindowHandle, WindowId};

use super::{Fresh, Opening, Settings};

#[derive(Clone)]
pub(crate) struct PluginOrigin {
    pub(crate) kernel: Weak<Kernel>,
    pub(crate) owner: PluginState,
}

fn plugin(target: &Target) -> Option<&str> {
    let id = match target {
        Target::Plugin(id) => id,
        Target::Field { page, plugin: Some(id), .. }
            if !matches!(*page, MARKET | "pluginMarket" | "插件市场" | "Plugin market") => id,
        _ => return None,
    };
    app_kernel::is_plugin_id(id).then_some(id)
}

fn installed(kernel: &Kernel, id: &str) -> Option<PluginState> {
    match kernel.plugin_states().remove(id)? {
        PluginRecord::Installed(owner) => Some(owner),
        PluginRecord::Unknown => None,
    }
}

impl PluginOrigin {
    fn capture(desk: &Desk, target: &Target) -> Option<Self> {
        let id = plugin(target)?;
        let kernel = desk.plugin_kernel()?;
        let owner = installed(&kernel, id)?;
        owner.same_package(&owner)?;
        Some(Self { kernel: Arc::downgrade(&kernel), owner })
    }

    fn matches(&self, desk: &Desk, target: &Target) -> bool {
        let Some(id) = plugin(target) else { return false };
        let Some(kernel) = desk.plugin_kernel() else { return false };
        self.kernel.ptr_eq(&Arc::downgrade(&kernel))
            && installed(&kernel, id).and_then(|now| self.owner.same_package(&now)) == Some(true)
    }
}

pub(super) struct Visit {
    target: Option<Target>,
    origin: Option<PluginOrigin>,
}

impl Visit {
    fn valid(&self, desk: &Desk) -> bool {
        self.origin.as_ref().is_none_or(|origin| {
            self.target.as_ref().is_some_and(|target| origin.matches(desk, target))
        })
    }
}

impl Opening {
    pub(super) fn new(visit: Rc<Visit>) -> Self {
        Self { plain: visit.target.is_none(), visit, quit: false }
    }

    pub(super) fn wants_window(&self, settings: &Settings) -> bool {
        settings.current(&self.visit) && (self.plain || self.quit || self.visit.valid(&settings.desk))
    }

    fn deliver(&self, settings: &Settings, visit: impl FnOnce(Target, Option<PluginOrigin>) -> bool) -> bool {
        if !settings.current(&self.visit) { return false; }
        if !self.visit.valid(&settings.desk) { return self.plain || self.quit; }
        let Some(target) = &self.visit.target else { return true };
        visit(target.clone(), self.visit.origin.clone()) || self.plain || self.quit
    }

    fn raise(&self, settings: &Settings, id: WindowId, raise: impl FnOnce()) {
        if settings.fresh_window().is_some_and(|window| window.window_id() == id)
            && self.wants_window(settings)
        {
            raise();
        }
    }

    fn defer_raise(&self, settings: &Settings, id: WindowId, raise: impl FnOnce() + 'static, cx: &App) {
        let settings = settings.clone();
        let request = self.clone();
        cx.spawn(async move |cx| {
            let Some(window) = settings.fresh_window() else { return };
            if window.window_id() == id && cx.update(|cx| window.entity(cx).is_ok()) {
                request.raise(&settings, id, raise);
            }
        }).detach();
    }
}

impl Settings {
    pub(super) fn receive(&self, target: Option<Target>, origin: Option<PluginOrigin>) -> Option<Rc<Visit>> {
        if self.quitting.get() { return None; }
        if target.is_none() && let Fresh::Opening(opening) = &mut *self.fresh.borrow_mut() {
            opening.plain = true;
            return None;
        }
        let origin = match origin {
            Some(original) => {
                if !original.matches(&self.desk, target.as_ref()?) { return None; }
                Some(original)
            }
            None => target.as_ref().and_then(|target| PluginOrigin::capture(&self.desk, target)),
        };
        let visit = Rc::new(Visit { target, origin });
        self.latest.replace(Rc::downgrade(&visit));
        Some(visit)
    }

    pub(super) fn current(&self, visit: &Rc<Visit>) -> bool {
        !self.quitting.get() && self.latest.borrow().ptr_eq(&Rc::downgrade(visit))
    }

    pub(super) fn present(
        &self, handle: WindowHandle<FreshSettings>, request: &Opening, attaching: bool, cx: &mut App,
    ) -> bool {
        let id = handle.window_id();
        handle.update(cx, |view, window, cx| {
            if attaching {
                self.fresh_entity.replace(Some(cx.entity().downgrade()));
                let settings = self.clone();
                view.on_flush(move |task, cx| settings.push_closing(task, cx));
            }
            if !request.wants_window(self)
                || !self.prepare_visit(request, attaching, view, window, cx)
            {
                if attaching && (self.quitting.get() || self.current(&request.visit)) {
                    window.remove_window();
                }
                return;
            }
            if request.quit {
                view.ask_quit(cx);
            }
            request.raise(self, id, || {
                cx.activate(true);
                if let Some(raise) = to_front(window) {
                    request.defer_raise(self, id, raise, cx);
                } else {
                    request.raise(self, id, || window.activate_window());
                }
            });
        }).is_ok()
    }

    fn prepare_visit(
        &self, request: &Opening, attaching: bool, view: &mut FreshSettings, window: &mut Window,
        cx: &mut Context<FreshSettings>,
    ) -> bool {
        if (attaching || request.visit.target.is_some()) && let Some(kernel) = self.desk.plugin_kernel() {
            view.connect_plugins(kernel, cx);
        }
        #[cfg(debug_assertions)]
        if attaching {
            let layout = self.layout.borrow().clone();
            if let Some(layout) = layout {
                view.arrange(layout, cx);
            }
            if let Some(place) = self.place.take() {
                view.resume(place, window, cx);
            }
        }
        request.deliver(self, |target, origin| match origin {
            Some(origin) => {
                let settings = self.clone();
                let current_visit = Rc::clone(&request.visit);
                let checked = CheckedVisit::new(target, origin.owner, move |_| {
                    settings.current(&current_visit) && current_visit.valid(&settings.desk)
                });
                view.visit_checked(checked, window, cx)
            }
            None => {
                view.visit(target, window, cx);
                true
            }
        })
    }
}

#[cfg(test)]
mod tests;
