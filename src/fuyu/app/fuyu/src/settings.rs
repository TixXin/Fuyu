mod quit;
mod view_mount;

use std::{
    cell::{OnceCell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::Preferences;
use app_shell_native::{in_dock, to_front};
use app_shell_settings::{Desk, FreshSettings, OpenFresh, OpenSettings, SettingsWindow, Target, open, open_fresh};
use app_shell_ui::{Island, IslandRoute};
use gpui::{App, Context, Entity, Render, Window, WindowHandle, WindowId};

use crate::plugins::Bridge;

const OLD_WINDOW: bool = false;

#[derive(Default)]
enum Shown {
    #[default]
    Closed,
    Opening(Target),
    Open(WindowHandle<SettingsWindow>),
}

#[derive(Default)]
enum Fresh {
    #[default]
    Closed,
    Opening(Option<Target>),
    Open(WindowHandle<FreshSettings>),
}

#[derive(Clone)]
pub struct Settings {
    kept: Preferences,
    desk: Arc<Desk>,
    plugins: Rc<OnceCell<Weak<Bridge>>>,
    island: Rc<OnceCell<IslandRoute>>,
    shown: Rc<RefCell<Shown>>,
    fresh: Rc<RefCell<Fresh>>,
    quit: Rc<RefCell<quit::Prompt>>,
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
            shown: Rc::default(),
            fresh: Rc::default(),
            quit: Rc::default(),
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

    pub fn use_plugins(&self, plugins: &Rc<Bridge>) {
        self.plugins.get_or_init(|| Rc::downgrade(plugins));
    }

    pub fn use_island(&self, island: Option<IslandRoute>) {
        if let Some(island) = island {
            self.island.get_or_init(|| island);
        }
    }

    fn connect_pages(&self, settings: &mut SettingsWindow, window: &mut Window, cx: &mut Context<SettingsWindow>) {
        let Some(bridge) = self.plugins.get().and_then(Weak::upgrade) else { return };
        let Some(kernel) = self.desk.plugin_kernel() else {
            settings.wait_for_plugin_pages();
            return;
        };
        bridge.connect_settings(kernel, settings, window, cx);
    }

    fn connect_fresh(&self, cx: &mut App) {
        if let (Some(window), Some(kernel)) = (self.fresh_window(), self.desk.plugin_kernel()) {
            let _ = window.update(cx, |view, _, cx| view.connect_plugins(kernel, cx));
        }
    }

    fn window(&self) -> Option<WindowHandle<SettingsWindow>> {
        match &*self.shown.borrow() {
            Shown::Open(window) => Some(*window),
            Shown::Closed | Shown::Opening(_) => None,
        }
    }

    pub fn show(&self, target: Target, cx: &mut App) {
        if OLD_WINDOW {
            return self.show_old(target, cx);
        }
        let island = self.island.get().and_then(|route| route.handle().entity(cx).ok());
        self.show_fresh_at(Some(target), island, cx);
    }

    pub fn show_without_island(&self, target: Target, cx: &mut App) {
        if OLD_WINDOW {
            return self.show_old(target, cx);
        }
        self.show_fresh_at(Some(target), None, cx);
    }

    fn show_old(&self, target: Target, cx: &mut App) {
        if let Shown::Opening(wanted) = &mut *self.shown.borrow_mut() {
            *wanted = target;
            return;
        }
        if let Some(window) = self.window() && to_the_front(window, |settings, window, cx| {
            self.connect_pages(settings, window, cx);
            settings.go(target.clone(), window, cx);
        }, cx) {
            return;
        }
        self.shown.replace(Shown::Opening(target.clone()));
        in_dock(true);
        let waiting = self.plugins.get().is_some() && self.desk.plugin_kernel().is_none();
        let wants_plugin = matches!(target, Target::Plugin(_) | Target::Field {
            page: app_shell_settings::PLUGINS, plugin: Some(_), ..
        });
        let target = if waiting && wants_plugin {
            Target::Page(app_shell_settings::PLUGINS)
        } else {
            target
        };
        let opening = open(OpenSettings { source: self.desk(), target: target.clone() }, cx);
        let here = self.clone();
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                let before = here.shown.replace(Shown::Open(window));
                cx.update(|cx| {
                    to_the_front(window, |settings, window, cx| {
                        here.connect_pages(settings, window, cx);
                        let started = waiting && here.desk.plugin_kernel().is_some();
                        if let Shown::Opening(wanted) = before && (wanted != target || started) {
                            settings.go(wanted, window, cx);
                        }
                    }, cx);
                });
            }
            Err(error) => {
                here.shown.replace(Shown::Closed);
                here.leave_dock();
                log::error!("the settings window did not open: {error:#}");
            }
        })
        .detach();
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

    pub fn show_fresh_at(&self, target: Option<Target>, island: Option<Entity<Island>>, cx: &mut App) {
        if let Fresh::Opening(wanted) = &mut *self.fresh.borrow_mut() {
            if target.is_some() {
                *wanted = target;
            }
            return;
        }
        if let Some(window) = self.fresh_window() && to_the_front(window, |view, window, cx| {
            if let Some(target) = target.clone() {
                if let Some(kernel) = self.desk.plugin_kernel() {
                    view.connect_plugins(kernel, cx);
                }
                view.visit(target, window, cx);
            }
        }, cx) {
            return;
        }
        self.fresh.replace(Fresh::Opening(target));
        in_dock(true);
        let opening = open_fresh(OpenFresh { source: self.desk(), kept: self.kept.clone(), island }, cx);
        let here = self.clone();
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                let before = here.fresh.replace(Fresh::Open(window));
                cx.update(|cx| here.connect_fresh(cx));
                #[cfg(debug_assertions)]
                cx.update(|cx| {
                    let _ = window.update(cx, |view, window, cx| {
                        if let Some(layout) = here.layout.borrow().clone() {
                            view.arrange(layout, cx);
                        }
                        if let Some(place) = here.place.take() {
                            view.resume(place, window, cx);
                        }
                    });
                });
                cx.update(|cx| {
                    to_the_front(window, |view, window, cx| {
                        if let Fresh::Opening(Some(wanted)) = before {
                            view.visit(wanted, window, cx);
                        }
                    }, cx);
                });
            }
            Err(error) => {
                here.fresh.replace(Fresh::Closed);
                here.leave_dock();
                log::error!("the new settings window did not open: {error:#}");
            }
        })
        .detach();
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
        let nothing_open = matches!(&*self.shown.borrow(), Shown::Closed) && matches!(&*self.fresh.borrow(), Fresh::Closed);
        if nothing_open {
            in_dock(false);
        }
    }

    fn closed(&self, id: WindowId, cx: &mut App) {
        if matches!(*self.quit.borrow(), quit::Prompt::Open(window) if window.window_id() == id) {
            self.quit.replace(quit::Prompt::Closed);
            return;
        }
        if self.window().is_some_and(|window| window.window_id() == id) {
            self.shown.replace(Shown::Closed);
        } else if self.fresh_window().is_some_and(|window| window.window_id() == id) {
            self.fresh.replace(Fresh::Closed);
        } else {
            return;
        }
        if let Some(bridge) = self.plugins.get().and_then(Weak::upgrade) {
            bridge.settings_closed(id, cx);
        }
        self.leave_dock();
    }

    pub fn reload(&self, cx: &mut App) {
        if let Some(window) = self.window() {
            drop(window.update(cx, |settings, window, cx| {
                self.connect_pages(settings, window, cx);
                settings.reload(window, cx);
            }));
        }
        self.connect_fresh(cx);
        if let Some(window) = self.fresh_window() {
            drop(window.update(cx, |settings, _, cx| settings.reload(cx)));
        }
    }
}

#[cfg(target_os = "macos")]
impl Settings {
    pub fn bring(&self, cx: &mut App) {
        let comes_by_itself = matches!(&*self.shown.borrow(), Shown::Opening(_)) || matches!(&*self.fresh.borrow(), Fresh::Opening(_));
        let is_raised = self.fresh_window().is_some_and(|window| to_the_front(window, |_, _, _| {}, cx))
            || self.window().is_some_and(|window| to_the_front(window, |_, _, _| {}, cx));
        if !comes_by_itself && !is_raised {
            self.show(Target::Overview, cx);
        }
    }

    pub fn is_open(&self) -> bool {
        self.fresh_window().is_some() || self.window().is_some()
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

    fn settings(folder: &std::path::Path, cx: &mut TestAppContext) -> Settings {
        cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            Settings::new(Preferences::open(folder.join("settings.json")).0, cx)
        })
    }

    fn page(settings: &Settings, cx: &mut TestAppContext) -> String {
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
}
