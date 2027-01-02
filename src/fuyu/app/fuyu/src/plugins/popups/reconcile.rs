use std::rc::Rc;

use app_kernel::{OpenGuard, OpenTarget, Plugin, Status};
use app_shell_ui::{Popup, Stays};
use fuyu_api::{Failure, Point, PointEntry};
use fuyu_contracts_island::{TaskbarWindow, UpdateWindow};
use gpui::App;

use super::{At, Bridge, Held, Inside, Native, edge, menu_anchor, missing};

pub(super) struct Checked {
    pub(super) at: At,
    pub(super) point: PointEntry,
    pub(super) edge: Option<edge::Declaration>,
    pub(super) taskbar: Option<TaskbarWindow>,
    pub(super) existing: Option<Held>,
    pub(super) opening: Option<OpenTarget>,
    pub(super) quiet: bool,
    pub(super) auto_opened: bool,
    replaced_hidden: bool,
}

pub(super) fn point<'a>(owner: Option<&'a Plugin>, at: &At) -> Result<&'a PointEntry, Failure> {
    let owner = owner.ok_or_else(missing)?;
    if matches!(owner.status, Status::Off { .. } | Status::NotNeeded | Status::Broken { .. }) {
        return Err(missing());
    }
    let manifest = owner.manifest.as_ref().ok_or_else(missing)?;
    let id = at.surface.id.split('#').next().ok_or_else(missing)?;
    manifest
        .points
        .iter()
        .find(|point| point.kind == Point::Window && point.id == id)
        .ok_or_else(missing)
}

type Declaration<'a> = Result<(&'a PointEntry, Option<edge::Declaration>, Option<TaskbarWindow>), Failure>;

fn declaration<'a>(owner: Option<&'a Plugin>, at: &At) -> Declaration<'a> {
    let point = point(owner, at)?;
    let manifest = owner.and_then(|plugin| plugin.manifest.as_ref()).ok_or_else(missing)?;
    let edge = edge::Declaration::read(point, at, manifest)?;
    let taskbar = TaskbarWindow::of(point)?;
    Ok((point, edge, taskbar))
}

fn changing(owner: &Plugin) -> bool {
    matches!(owner.status, Status::Starting | Status::Waiting { .. } | Status::Updating)
}

fn reopen() -> Failure {
    Failure::new(Failure::NOT_FOUND, concat!(
        "找不到窗口。请在用户操作时用原实例名重新打开。 / ",
        "Window not found. On a user action, call open_instance (Rust) or open_window (Node) with the same instance."
    ))
}

pub(super) fn closed() -> Failure {
    Failure::new(Failure::CANCELLED, "window closed")
}

pub(super) struct ActiveBridge {
    bridge: Rc<Bridge>,
    _guard: Option<OpenGuard>,
}

impl std::ops::Deref for ActiveBridge {
    type Target = Bridge;

    fn deref(&self) -> &Bridge {
        &self.bridge
    }
}

impl Native {
    pub(super) fn hide_from_capture(&self, on: bool, cx: &mut App) -> Result<(), Failure> {
        let done = match self {
            Self::Popup(popup) => popup.update(cx, |popup, _| popup.hide_from_capture(on)),
            Self::Strip(strip) => strip.update(cx, |strip, _| strip.hide_from_capture(on)),
            Self::Page(_) => false,
        };
        done.then_some(()).ok_or_else(super::unsupported)
    }
}

impl Inside {
    fn registered(&self) -> Option<Rc<Bridge>> {
        self.bridge.upgrade().filter(|bridge| {
            bridge.popups.borrow().get(&self.at).is_some_and(|held| std::ptr::eq(self, &*held.host))
        })
    }

    pub(super) fn callback(&self, cx: &mut App) -> Option<ActiveBridge> {
        let active = self.bridge();
        if active.is_none() && let Some(bridge) = self.registered() {
            bridge.remove_window(&self.at, cx);
        }
        active
    }

    pub(super) fn bridge(&self) -> Option<ActiveBridge> {
        let bridge = self.registered()?;
        let guard = match &*self.opening.borrow() {
            Some(target) => Some(target.try_enter(bridge.kernel()?.as_ref(), &self.at.plugin, Point::Window)?),
            None => None,
        };
        Some(ActiveBridge { bridge, _guard: guard })
    }

    pub(super) fn page_is_current(&self, bridge: &Bridge) -> bool {
        match &*self.page_owner.borrow() {
            Some(expected) => bridge.page_owner_is_current(&self.at.plugin, expected),
            None => true,
        }
    }

    pub(super) fn page_callback(&self, cx: &mut App) -> Option<ActiveBridge> {
        let active = self.bridge().filter(|bridge| self.page_is_current(bridge));
        if active.is_none() && let Some(bridge) = self.registered() {
            bridge.remove_window(&self.at, cx);
        }
        active
    }

    fn replaced_while_opening(&self, owner: Option<&Plugin>) -> bool {
        self.opening.borrow().as_ref().is_some_and(|target| !owner.is_some_and(|owner| target.belongs_to(owner)))
    }

    fn matches(&self, declared: &Declaration<'_>) -> bool {
        declared.as_ref().is_ok_and(|(_, edge, taskbar)| {
            edge.as_ref() == self.edge.as_ref().map(|dock| &dock.declared) && taskbar == &self.taskbar
        })
    }

    fn page_replaced(&self, owner: Option<&Plugin>) -> bool {
        let Some(expected) = self.page_owner.borrow().clone() else { return false };
        let Some(owner) = owner else { return true };
        matches!(owner.status, Status::Updating | Status::Off { .. } | Status::Broken { .. } | Status::NotNeeded)
            || !owner.manifest.as_ref().is_some_and(|now| expected.ptr_eq(&std::sync::Arc::downgrade(now)))
    }

    fn stale(&self, plugins: &[Plugin]) -> bool {
        let owner = plugins.iter().find(|plugin| plugin.id == self.at.plugin);
        self.replaced_while_opening(owner)
            || self.page_replaced(owner)
            || (!owner.is_some_and(changing) && !self.matches(&declaration(owner, &self.at)))
    }

    pub(super) fn confirm_popup(&self, bridge: &Bridge, cx: &mut App) -> bool {
        let stale = bridge.kernel().is_some_and(|kernel| self.stale(&kernel.plugins())) || !self.page_is_current(bridge);
        if stale {
            bridge.remove_window(&self.at, cx);
            return false;
        }
        true
    }
}

pub(super) fn page_owner_is_current_in(
    kernel: &app_kernel::Kernel,
    plugin: &str,
    expected: &std::sync::Weak<fuyu_api::Manifest>,
) -> bool {
    let Some(expected) = expected.upgrade() else { return false };
    let Some(app_kernel::PluginRecord::Installed(state)) = kernel.plugin_states().remove(plugin) else {
        return false;
    };
    state.saved_on()
        && !state.paused
        && !state.runtime_blocked
        && !state.update_pending
        && !matches!(state.status, Some(Status::Updating | Status::Off { .. } | Status::Broken { .. } | Status::NotNeeded))
        && state.matches_manifest(&expected) == Some(true)
}

impl Bridge {
    pub(super) fn page_owner_is_current(&self, plugin: &str, expected: &std::sync::Weak<fuyu_api::Manifest>) -> bool {
        self.kernel().is_some_and(|kernel| page_owner_is_current_in(&kernel, plugin, expected))
    }

    pub(crate) fn gesture_popup(&self, plugin: &str, target: OpenTarget, cx: &mut App) {
        if target.is_gesture_window() && !target.action_expired() {
            self.request_window(plugin, target, None, true, cx);
        }
    }

    pub fn sync_windows(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let settings = self.places.taskbar.borrow().clone();
        self.set_taskbar(settings, cx);
        let plugins = kernel.plugins();
        if !self.popups.borrow().is_empty() {
            self.sync_declarations(&plugins, cx);
        }
        self.sync_auto_taskbars(&plugins, cx);
    }

    fn sync_declarations(&self, plugins: &[Plugin], cx: &mut App) {
        let stale: Vec<_> = self.popups.borrow().values()
            .filter(|held| held.host.stale(plugins))
            .map(|held| held.host.at.clone())
            .collect();
        for at in stale {
            self.places.taskbar_auto_tried.borrow_mut().remove(&at.name());
            self.remove_window(&at, cx);
        }
    }

    pub(super) fn check_declared(&self, at: &At) -> Result<(), Failure> {
        let plugins = self.kernel().ok_or_else(missing)?.plugins();
        point(plugins.iter().find(|plugin| plugin.id == at.plugin), at).map(|_| ())
    }

    pub(super) fn check_window(
        &self, at: At, menu: Option<&menu_anchor::Click<'_>>, cx: &mut App,
    ) -> Result<Checked, Failure> {
        let plugins = self.kernel().ok_or_else(missing)?.plugins();
        let owner = plugins.iter().find(|plugin| plugin.id == at.plugin);
        if let Some(click) = menu {
            click.check(owner.ok_or_else(missing)?)?;
        }
        self.reconcile_window(at, owner, cx)
    }

    fn reconcile_window(&self, at: At, owner: Option<&Plugin>, cx: &mut App) -> Result<Checked, Failure> {
        let declared = declaration(owner, &at);
        let mut existing = self.popups.borrow().get(&at).cloned();
        let mut replaced_hidden = false;
        if let Some(held) = &existing
            && (held.host.replaced_while_opening(owner) || held.host.page_replaced(owner) || !held.host.matches(&declared))
        {
            if owner.is_some_and(changing) {
                return Err(Failure::new(Failure::NOT_READY, "插件还没准备好，请稍后再试 / Plugin not ready. Try again shortly."));
            }
            replaced_hidden = held.host.hidden.get();
            self.remove_window(&at, cx);
            existing = None;
        }
        let (point, edge, taskbar) = declared?;
        Ok(Checked {
            at,
            point: point.clone(),
            edge,
            taskbar,
            existing,
            opening: None,
            quiet: false,
            auto_opened: false,
            replaced_hidden,
        })
    }

    pub(super) fn restore_replaced(
        &self, checked: Checked, request: &UpdateWindow, by_user: bool, cx: &mut App,
    ) -> Result<Option<Rc<Inside>>, Failure> {
        if request.visible != Some(true) {
            return Err(missing());
        }
        if !checked.replaced_hidden {
            return Err(reopen());
        }
        self.show_checked(checked, None, false, None, Some((request, by_user)), cx).map(Some)
    }

    pub(super) fn remove_window(&self, at: &At, cx: &mut App) {
        let Some(held) = self.popups.borrow_mut().remove(at) else { return };
        self.close_previews(at, cx);
        let host = held.host;
        Self::drop_getting(&host, cx);
        let opening = host.opening.borrow().is_some();
        let obsolete_page = host.page_owner.borrow().is_some() && !host.page_is_current(self);
        if let Native::Page(page) = &held.native {
            let info = host.info.borrow();
            let place = (info.bounds.x, info.bounds.y);
            let keeps = !opening && info.visible && host.stays == Stays::UntilClosedWhereItWasPut;
            drop(info);
            if keeps {
                self.put_down(at, Some(place), cx);
            }
            page.stop(self, cx);
        }
        let mut released_strip = false;
        if let Native::Popup(popup) = held.native {
            if !opening && host.stays == Stays::UntilClosedWhereItWasPut && popup.read(cx).is_open()
                && let Some(frame) = popup.read(cx).frame_on_screen()
            {
                self.put_down(at, Some((frame.left, frame.top)), cx);
            }
            popup.update(cx, Popup::close);
        } else if let Native::Strip(strip) = held.native {
            let had_slots = !self.places.taskbar_slots.borrow().owned_by(&at.name()).is_empty();
            strip.update(cx, |strip, cx| strip.stop_now(cx));
            released_strip = had_slots;
        }
        self.hold_parent(&host, cx);
        host.info.borrow_mut().closed = true;
        host.answered(Err(closed()));
        if obsolete_page {
            host.window.set(None);
            let was_visible = std::mem::replace(&mut host.info.borrow_mut().visible, false);
            if was_visible {
                if let Some(pane) = host.pane.take() {
                    pane.update(cx, |pane, _| pane.shut());
                }
                host.readers.take();
                self.surface_seen(at, false, cx);
            }
            self.rooms.borrow_mut().remove(at);
        } else if host.info.borrow().visible {
            host.seen(self, None, cx);
        } else {
            self.rooms.borrow_mut().remove(at);
            if !opening {
                host.publish(self);
            }
        }
        self.views.borrow_mut().remove(at);
        self.refresh.borrow_mut().forget(at);
        self.failed.borrow_mut().remove(at);
        self.drawn.borrow_mut().remove(at);
        self.escaped.borrow_mut().remove(at);
        self.escape_forgotten(at);
        if released_strip {
            self.notify_other_strips(cx);
        }
    }
}

#[cfg(test)]
mod gesture;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod received {
    use std::{cell::Cell, rc::Rc, sync::Arc};

    use app_kernel::News;
    use app_shell_core::arbiter::desk::Desk;
    use app_shell_ui::{Deed, Host, Island, PageEntry, PopupHost, Room};
    use fuyu_api::{Caller, Inbound, Point};
    use fuyu_contracts_island::{OpenInstance, UpdateWindow};
    use gpui::{AnyElement, App, Empty, IntoElement, Pixels, Size, TestAppContext, Window};
    use serde_json::json;
    use tokio::runtime::{Builder, Runtime};

    use super::{At, Bridge};
    use crate::offer::fake::{World, lock, plain};

    const ID: &str = "@a/document";
    const VIEWS: &str = r#"
points = [
    { kind = "island.page/v2", id = "first", title = { zh = "页", en = "Page" } },
    { kind = "plugin-window/v1", id = "doc", title = { zh = "窗", en = "Document" }, window = "small" },
    { kind = "plugin-window/v1", id = "peek", title = { zh = "侧", en = "Preview" }, window = "side", beside = "doc" },
]
commands = [
    { id = "page", title = { zh = "页", en = "Page" }, opens_island = true, accepts = ["files"] },
    { id = "window", title = { zh = "开", en = "Open" }, view = "doc", accepts = ["files"] },
    { id = "side", title = { zh = "侧", en = "Preview" }, view = "peek", accepts = ["files"] },
    { id = "sync", title = { zh = "同步", en = "Sync" } },
]
"#;

    struct Wing(Cell<usize>);
    impl Host for Wing {
        fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement { Empty.into_any_element() }
        fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement { Empty.into_any_element() }
        fn told(&self, _: Deed, _: &mut App) {}
        fn utc_offset_minutes(&self) -> i32 { 0 }
        fn opens_beside(&self, page: &str, by_user: bool, _: &mut App) -> bool {
            assert!(by_user && page == "@a/document#first");
            self.0.set(self.0.get() + 1);
            self.0.get() == 1
        }
    }

    fn setup(cx: &mut TestAppContext) -> (Runtime, World) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = World::new();
            world.fakes.script("views", || plain(&[], |message, out| {
                if let Inbound::Command { id, .. } = message { out.done(*id, json!(null)); }
                Ok(())
            }));
            world.install(ID, "views", VIEWS).await;
            world.up(ID).await;
            world
        });
        (runtime, world)
    }

    async fn receive(world: &World, command: &str) -> News {
        let package = world.kernel.receiver_packages().next().unwrap();
        lock(&world.news).clear();
        world.kernel.dispatch(
            (ID, Arc::downgrade(&package)), command, "files", json!({"files":["sample.txt"]}),
            (Caller::new().with_by_user(true), None), || Ok(()),
        ).await.unwrap();
        lock(&world.news).drain(..).find(|n| matches!(n, News::Open { .. } | News::OpenWindow { .. })).unwrap()
    }

    #[gpui::test]
    fn delayed_requests_leave_the_hidden_island_and_the_replacements_window_alone(cx: &mut TestAppContext) {
        let (runtime, world) = setup(cx);
        let (bridge, teller) = Bridge::new(false);
        let wanted = Rc::new(Cell::new(false));
        let calls = wanted.clone();
        bridge.on_wanted(move || calls.set(true));
        let wing = Rc::new(Wing(Cell::new(0)));
        let host = wing.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        island.update(cx, |island, window, cx| island.show(false, window, cx)).unwrap();
        bridge.kernel.replace(Some(world.kernel.clone()));
        teller.ready(world.kernel.clone());
        for command in ["page", "side", "window"] {
            teller.news(runtime.block_on(receive(&world, command)));
        }
        runtime.block_on(world.install(ID, "views", VIEWS));
        let request = OpenInstance { window: "doc".into(), ..Default::default() };
        let current = cx.update(|cx| bridge.show_window(ID, request, false, cx)).unwrap();
        cx.run_until_parked();
        assert!(current.info.borrow().visible);
        let hide = UpdateWindow { id: "doc".into(), visible: Some(false), ..Default::default() };
        cx.update(|cx| bridge.change_window(ID, hide, true, cx)).unwrap();
        cx.run_until_parked();
        cx.update(|cx| bridge.feed(island, cx));
        cx.run_until_parked();
        assert!(!wanted.get() && wing.0.get() == 0);
        island.update(cx, |island, _, _| assert!(!island.is_open())).unwrap();
        assert!(current.bridge().is_some() && current.hidden.get() && !current.info.borrow().visible);
        assert_eq!(bridge.popups.borrow().len(), 1);
        runtime.block_on(world.kernel.command(ID, "sync", None)).unwrap();
        assert_eq!(world.heard(ID, "handed-back"), 0);
        teller.news(runtime.block_on(receive(&world, "page")));
        cx.run_until_parked();
        assert!(wanted.get() && wing.0.get() == 1);
        island.update(cx, |island, _, _| assert!(!island.is_open())).unwrap();
        teller.news(runtime.block_on(receive(&world, "page")));
        teller.news(runtime.block_on(receive(&world, "side")));
        cx.run_until_parked();
        assert_eq!(wing.0.get(), 2);
        island.update(cx, |island, _, _| assert_eq!(island.active_page().unwrap().as_ref(), "@a/document#first")).unwrap();
        runtime.block_on(world.kernel.command(ID, "sync", None)).unwrap();
        assert_eq!(world.heard(ID, "handed-back"), 1);
        cx.update(|cx| bridge.close_popup(ID, "doc", cx));
        runtime.block_on(world.kernel.close());
    }

    #[gpui::test]
    fn a_late_failure_before_first_show_cannot_reach_a_replacement(cx: &mut TestAppContext) {
        let (runtime, world) = setup(cx);
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let News::OpenWindow { plugin, window, at } = runtime.block_on(receive(&world, "window")) else { panic!() };
        let key = At::new(ID, Point::Window, "doc");
        let pending = cx.update(|cx| {
            bridge.open_popup(&plugin, window, at, cx);
            bridge.popups.borrow()[&key].host.clone()
        });
        runtime.block_on(world.install(ID, "views", VIEWS));
        cx.update(|cx| PopupHost::failed(&*pending, cx));
        cx.run_until_parked();
        assert!(!bridge.active(&key));
        assert!(bridge.popups.borrow().is_empty());
        let News::OpenWindow { window, .. } = runtime.block_on(receive(&world, "window")) else { panic!() };
        cx.update(|cx| bridge.open_popup(ID, window, None, cx));
        cx.run_until_parked();
        assert!(bridge.active(&key));
        cx.update(|cx| PopupHost::failed(&*pending, cx));
        assert!(bridge.active(&key));
        cx.update(|cx| bridge.close_popup(ID, "doc", cx));
        runtime.block_on(world.kernel.command(ID, "sync", None)).unwrap();
        assert_eq!(world.heard(ID, "handed-back"), 0);
        runtime.block_on(world.kernel.close());
    }
}
