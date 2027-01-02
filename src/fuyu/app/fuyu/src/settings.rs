mod quit;
mod update_dialog;
mod view_mount;
mod visit;

use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::Preferences;
use app_shell_native::{in_dock, to_front};
use app_shell_settings::{Desk, FreshSettings, OpenFresh, Target, open_fresh};
use app_shell_ui::{Island, IslandRoute};
use futures::{FutureExt, future::Shared};
use gpui::{App, AsyncApp, Context, Entity, Render, Task, WeakEntity, Window, WindowHandle, WindowId};

use crate::plugins::Bridge;
pub(crate) use visit::PluginOrigin;
use visit::Visit;

#[derive(Clone)]
struct Opening {
    visit: Rc<Visit>,
    plain: bool,
    quit: bool,
}

#[derive(Default)]
enum Fresh {
    #[default]
    Closed,
    Opening(Opening),
    Open(WindowHandle<FreshSettings>),
}

#[derive(Default)]
struct Closing {
    seq: u64,
    task: Option<Shared<Task<()>>>,
}

#[derive(Clone)]
pub struct Settings {
    kept: Preferences,
    desk: Arc<Desk>,
    plugins: Rc<OnceCell<Weak<Bridge>>>,
    island: Rc<OnceCell<IslandRoute>>,
    fresh: Rc<RefCell<Fresh>>,
    latest: Rc<RefCell<Weak<Visit>>>,
    fresh_entity: Rc<RefCell<Option<WeakEntity<FreshSettings>>>>,
    closing: Rc<RefCell<Closing>>,
    quitting: Rc<Cell<bool>>,
    quit: Rc<RefCell<quit::Prompt>>,
    update_dialog: Rc<RefCell<update_dialog::Dialog>>,
    #[cfg(debug_assertions)]
    layout: Rc<RefCell<Option<app_shell_settings::SettingsLayout>>>,
    #[cfg(debug_assertions)]
    place: Rc<RefCell<Option<app_shell_settings::SettingsPlace>>>,
}

impl Settings {
    pub fn new(kept: Preferences, cx: &mut App) -> Self {
        let settings = Self {
            desk: Arc::new(Desk::new(kept.clone())),
            plugins: Rc::default(),
            island: Rc::default(),
            kept,
            fresh: Rc::default(),
            latest: Rc::default(),
            fresh_entity: Rc::default(),
            closing: Rc::default(),
            quitting: Rc::default(),
            quit: Rc::default(),
            update_dialog: Rc::default(),
            #[cfg(debug_assertions)]
            layout: Rc::default(),
            #[cfg(debug_assertions)]
            place: Rc::default(),
        };
        settings.provide_views(cx);
        let here = settings.clone();
        cx.on_window_closed(move |cx, id| here.closed(id, cx)).detach();
        settings
    }

    pub fn desk(&self) -> Arc<Desk> {
        Arc::clone(&self.desk)
    }

    pub fn kept(&self) -> &Preferences {
        &self.kept
    }

    pub fn use_plugins(&self, plugins: &Rc<Bridge>) {
        self.plugins.get_or_init(|| Rc::downgrade(plugins));
    }

    pub fn plugins(&self) -> Option<Rc<Bridge>> {
        self.plugins.get().and_then(Weak::upgrade)
    }

    pub fn use_island(&self, island: Option<IslandRoute>) {
        if let Some(island) = island {
            self.island.get_or_init(|| island);
        }
    }

    fn connect_fresh(&self, cx: &mut App) {
        if let (Some(window), Some(kernel)) = (self.fresh_window(), self.desk.plugin_kernel()) {
            let _ = window.update(cx, |view, _, cx| view.connect_plugins(kernel, cx));
        }
    }

    pub fn show(&self, target: Target, cx: &mut App) {
        self.show_with_origin(target, None, cx);
    }

    pub(crate) fn show_with_origin(&self, target: Target, origin: Option<PluginOrigin>, cx: &mut App) {
        let Some(visit) = self.receive(Some(target), origin) else { return };
        let island = self.island.get().and_then(|route| route.handle().entity(cx).ok());
        self.show_visit(visit, island, cx);
    }

    pub fn show_without_island(&self, target: Target, cx: &mut App) {
        self.show_fresh_at(Some(target), None, cx);
    }

    fn fresh_window(&self) -> Option<WindowHandle<FreshSettings>> {
        match &*self.fresh.borrow() {
            Fresh::Open(window) => Some(*window),
            Fresh::Closed | Fresh::Opening(_) => None,
        }
    }

    pub fn show_fresh(&self, island: Option<Entity<Island>>, cx: &mut App) {
        self.show_fresh_at(None, island, cx);
    }

    fn push_closing(&self, task: Shared<Task<()>>, cx: &mut App) {
        let mut closing = self.closing.borrow_mut();
        closing.seq = closing.seq.wrapping_add(1);
        let seq = closing.seq;
        let combined = match closing.task.take() {
            Some(prev) => cx.spawn(async move |_| {
                prev.await;
                task.await;
            }).shared(),
            None => task,
        };
        closing.task = Some(combined.clone());
        drop(closing);
        let slot = Rc::clone(&self.closing);
        cx.spawn(async move |_| {
            combined.await;
            let mut closing = slot.borrow_mut();
            if closing.seq == seq {
                closing.task = None;
            }
        }).detach();
    }

    pub fn flush_for_quit(&self, cx: &mut App) -> Option<Shared<Task<()>>> {
        self.quitting.set(true);
        let prior = self.closing.borrow().task.clone();
        let entity = self.fresh_entity.borrow().as_ref().and_then(WeakEntity::upgrade);
        let current = entity.map(|entity| entity.update(cx, |view, cx| view.drain_close(cx)));
        match (prior, current) {
            (None, None) => None,
            (Some(task), None) | (None, Some(task)) => Some(task),
            (Some(prior), Some(current)) => Some(cx.spawn(async move |_| {
                prior.await;
                current.await;
            }).shared()),
        }
    }

    pub fn show_fresh_at(&self, target: Option<Target>, island: Option<Entity<Island>>, cx: &mut App) {
        let Some(visit) = self.receive(target, None) else { return };
        self.show_visit(visit, island, cx);
    }

    fn show_visit(&self, visit: Rc<Visit>, island: Option<Entity<Island>>, cx: &mut App) {
        if !self.current(&visit) { return; }
        if let Fresh::Opening(opening) = &mut *self.fresh.borrow_mut() {
            opening.visit = visit;
            return;
        }
        let request = Opening::new(visit);
        if let Some(window) = self.fresh_window() {
            if self.present(window, &request, false, cx) || !self.current(&request.visit) {
                return;
            }
            self.fresh.replace(Fresh::Closed);
            self.fresh_entity.replace(None);
            self.leave_dock();
        }
        if !self.current(&request.visit) { return; }
        self.fresh.replace(Fresh::Opening(request));
        in_dock(true);
        let waiting = self.closing.borrow().task.clone();
        let here = self.clone();
        match waiting {
            Some(mut waiting) => {
                cx.spawn(async move |cx| {
                    loop {
                        waiting.await;
                        let next = here.closing.borrow().task.clone();
                        let Some(next) = next.filter(|task| task.peek().is_none()) else { break };
                        waiting = next;
                    }
                    let opening = cx.update(|cx| here.start_opening(island, cx));
                    let Some(opening) = opening else { return };
                    here.finish_opening(opening.await, cx);
                }).detach();
            }
            None => {
                let Some(opening) = self.start_opening(island, cx) else { return };
                cx.spawn(async move |cx| here.finish_opening(opening.await, cx)).detach();
            }
        }
    }

    fn opening(&self) -> Option<Opening> {
        match &*self.fresh.borrow() {
            Fresh::Opening(opening) => Some(opening.clone()),
            _ => None,
        }
    }

    fn start_opening(
        &self, island: Option<Entity<Island>>, cx: &mut App,
    ) -> Option<Task<gpui::Result<WindowHandle<FreshSettings>>>> {
        let request = self.opening()?;
        if !request.wants_window(self) {
            self.failed_opening();
            return None;
        }
        Some(open_fresh(OpenFresh { source: self.desk(), kept: self.kept.clone(), island }, cx))
    }

    fn finish_opening(&self, result: gpui::Result<WindowHandle<FreshSettings>>, cx: &mut AsyncApp) {
        if cx.update(|cx| self.attach_opened(result, cx)) {
            cx.update(|cx| self.ask_quit(cx));
        }
    }

    fn failed_opening(&self) -> bool {
        let Some(request) = self.opening() else { return false };
        self.fresh.replace(Fresh::Closed);
        self.latest.take();
        self.leave_dock();
        request.quit && !self.quitting.get()
    }

    fn attach_opened(&self, result: gpui::Result<WindowHandle<FreshSettings>>, cx: &mut App) -> bool {
        let window = match result {
            Ok(window) => window,
            Err(error) => {
                log::error!("the new settings window did not open: {error:#}");
                return self.failed_opening();
            }
        };
        if window.update(cx, |_, _, _| ()).is_err() {
            return self.failed_opening();
        }
        let Some(request) = self.opening() else { return false };
        if self.quitting.get() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return self.failed_opening();
        }
        self.fresh.replace(Fresh::Open(window));
        if !self.present(window, &request, true, cx) && self.current(&request.visit) {
            self.fresh.replace(Fresh::Closed);
            self.latest.take();
            self.fresh_entity.replace(None);
            self.leave_dock();
            return request.quit && !self.quitting.get();
        }
        false
    }

    #[cfg(debug_assertions)]
    pub fn preview(&self, layout: app_shell_settings::SettingsLayout, cx: &mut App) {
        self.layout.replace(Some(layout.clone()));
        if let Some(window) = self.fresh_window() {
            let _ = window.update(cx, |view, _, cx| view.arrange(layout, cx));
        }
    }

    #[cfg(debug_assertions)]
    pub fn bookmark(&self, cx: &mut App) -> Option<app_shell_settings::SettingsPlace> {
        self.fresh_window()?.update(cx, |view, window, cx| view.bookmark(window, cx)).ok()
    }

    #[cfg(debug_assertions)]
    pub fn resume(&self, place: app_shell_settings::SettingsPlace, cx: &mut App) {
        if let Some(window) = self.fresh_window() {
            let _ = window.update(cx, |view, window, cx| view.resume(place, window, cx));
        } else {
            self.place.replace(Some(place));
        }
    }

    fn leave_dock(&self) {
        if matches!(&*self.fresh.borrow(), Fresh::Closed) {
            in_dock(false);
        }
    }

    fn closed(&self, id: WindowId, cx: &mut App) {
        if self.close_update_dialog(id) {
            return;
        }
        if matches!(*self.quit.borrow(), quit::Prompt::Open(window) if window.window_id() == id) {
            self.quit.replace(quit::Prompt::Closed);
            return;
        }
        if self.fresh_window().is_none_or(|window| window.window_id() != id) {
            return;
        }
        self.fresh.replace(Fresh::Closed);
        self.latest.take();
        if let Some(entity) = self.fresh_entity.take().and_then(|weak| weak.upgrade()) {
            let task = entity.update(cx, |view, cx| view.drain_close(cx));
            self.push_closing(task, cx);
        }
        if let Some(bridge) = self.plugins.get().and_then(Weak::upgrade) {
            bridge.settings_closed(id, cx);
        }
        self.leave_dock();
    }

    pub fn reload(&self, cx: &mut App) {
        self.connect_fresh(cx);
        self.reload_update_dialog(cx);
        if let Some(window) = self.fresh_window() {
            drop(window.update(cx, |settings, _, cx| settings.reload(cx)));
        }
    }

    pub fn market_moved(&self, cx: &mut App) {
        self.connect_fresh(cx);
        if let Some(window) = self.fresh_window() {
            drop(window.update(cx, |settings, _, cx| settings.market_moved(cx)));
        }
    }

    pub fn refresh_page_files(&self, cx: &mut App) {
        if let Some(window) = self.fresh_window() {
            drop(window.update(cx, |settings, _, cx| settings.refresh_page_files(cx)));
        }
    }
}

#[cfg(target_os = "macos")]
impl Settings {
    pub fn bring(&self, cx: &mut App) {
        if let Fresh::Opening(opening) = &mut *self.fresh.borrow_mut() {
            opening.plain = true;
            return;
        }
        let is_raised = self.fresh_window().is_some_and(|window| to_the_front(window, |_, _, _| {}, cx));
        if !is_raised {
            self.show(Target::Overview, cx);
        }
    }

    pub fn is_open(&self) -> bool {
        self.fresh_window().is_some()
    }
}

fn to_the_front<V: Render>(window: WindowHandle<V>, first: impl FnOnce(&mut V, &mut Window, &mut Context<V>), cx: &mut App) -> bool {
    cx.activate(true);
    let turned = window.update(cx, |settings, window, cx| {
        first(settings, window, cx);
        let raise = to_front(window);
        if raise.is_none() {
            window.activate_window();
        }
        raise
    });
    if let Ok(Some(raise)) = turned {
        cx.spawn(async move |_| raise()).detach();
        return true;
    }
    turned.is_ok()
}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, Theme};
    use gpui::TestAppContext;

    use super::*;

    pub(super) fn settings(folder: &std::path::Path, cx: &mut TestAppContext) -> Settings {
        cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            Settings::new(Preferences::open(folder.join("settings.json")).0, cx)
        })
    }

    pub(super) fn page(settings: &Settings, cx: &mut TestAppContext) -> String {
        let place = cx.update(|cx| settings.bookmark(cx)).unwrap();
        serde_json::to_value(place).unwrap()["page"].as_str().unwrap().to_owned()
    }

    #[gpui::test]
    fn there_is_one_window_and_it_turns_to_what_was_asked_last(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path(), cx);
        let (first, last) = ("network", "tray");
        cx.update(|cx| {
            settings.show(Target::Overview, cx);
            settings.show(Target::Page(first), cx);
        });
        cx.run_until_parked();
        assert_eq!((cx.windows().len(), page(&settings, cx).as_str()), (1, first));
        cx.update(|cx| settings.show(Target::Page(last), cx));
        cx.run_until_parked();
        assert_eq!((cx.windows().len(), page(&settings, cx).as_str()), (1, last));
    }

    #[gpui::test]
    fn it_opens_again_after_it_was_closed(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path(), cx);
        for _ in 0..2 {
            cx.update(|cx| settings.show(Target::Overview, cx));
            cx.run_until_parked();
            cx.update(|cx| settings.reload(cx));
            let window = settings.fresh_window().unwrap();
            window.update(cx, |_, window, _| window.remove_window()).unwrap();
            cx.run_until_parked();
            assert!(settings.fresh_window().is_none() && cx.windows().is_empty());
        }
    }

    #[gpui::test]
    fn ask_quit_while_opening_defers_to_the_settings_modal(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path(), cx);
        cx.update(|cx| {
            settings.show(Target::Overview, cx);
            settings.ask_quit(cx);
        });
        assert!(matches!(*settings.fresh.borrow(), Fresh::Opening(Opening { quit: true, .. })));
        assert!(matches!(*settings.quit.borrow(), quit::Prompt::Closed));
        cx.run_until_parked();
        assert!(settings.fresh_window().is_some());
        assert!(matches!(*settings.quit.borrow(), quit::Prompt::Closed));
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn dead_handle_or_error_while_opening_resets_to_closed(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path(), cx);
        cx.update(|cx| settings.show(Target::Overview, cx));
        cx.run_until_parked();
        let dead = settings.fresh_window().unwrap();
        dead.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        let mut request = Opening::new(settings.receive(None, None).unwrap());
        request.quit = true;
        settings.fresh.replace(Fresh::Opening(request));
        let fallback = cx.update(|cx| settings.attach_opened(Ok(dead), cx));
        assert!(fallback);
        assert!(matches!(*settings.fresh.borrow(), Fresh::Closed));
        assert!(settings.fresh_entity.borrow().is_none());

        settings.fresh.replace(Fresh::Opening(Opening::new(settings.receive(None, None).unwrap())));
        let failed = cx.update(|cx| settings.attach_opened(Err(std::io::Error::other("boom").into()), cx));
        assert!(!failed);
        assert!(matches!(*settings.fresh.borrow(), Fresh::Closed));
    }

    #[gpui::test]
    fn reopening_waits_for_the_previous_close_flush_before_opening(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let settings = settings(folder.path(), cx);
        let (done, waited) = futures::channel::oneshot::channel::<()>();
        cx.update(|cx| {
            let gate = cx.spawn(async move |_| {
                let _ = waited.await;
            }).shared();
            settings.push_closing(gate, cx);
            settings.show(Target::Page("tray"), cx);
        });
        cx.run_until_parked();
        assert!(matches!(*settings.fresh.borrow(), Fresh::Opening(_)));
        assert!(cx.windows().is_empty());
        done.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!((cx.windows().len(), page(&settings, cx).as_str()), (1, "tray"));
    }
}
