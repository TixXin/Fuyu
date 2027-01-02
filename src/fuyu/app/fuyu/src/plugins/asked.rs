mod retry;

pub(super) use retry::{Retries, RetryNotice};

use app_kernel::OpenTarget;
use app_shell_core::{arbiter::attention::Cause, open::session::OpenedBy, pages::layout::Dock};
use app_shell_ui::Island;
use fuyu_api::Point;
use gpui::{App, Context, Window};

use super::{
    bridge::{At, Bridge},
    convert, home::HOME,
};

impl Bridge {
    fn accepts_request(&self, plugin: &str) -> bool {
        self.kernel().is_some_and(|kernel| kernel.accepts_ui_requests(plugin))
    }

    fn editing_home(&self, cx: &App) -> bool {
        self.board().is_some_and(|board| board.read(cx).is_editing())
    }

    pub(super) fn sync_home_hold(&self, island: &mut Island, cx: &mut Context<Island>) -> bool {
        let held = island.is_open() && !island.is_hidden()
            && island.active_page().map(|page| page.as_ref()) == Some(HOME)
            && self.editing_home(cx);
        island.hold_page(HOME, held, cx);
        held
    }

    fn replaces_home_in_wing(&self, key: &str, cx: &App) -> bool {
        if !self.editing_home(cx) || At::of(Point::IslandPage, HOME).and_then(|home| self.wings.window_of(&home)).is_none() {
            return false;
        }
        let layout = self.tray_layout.borrow();
        let sides = self.wing_sides();
        let home = layout.dock(HOME, sides);
        home != Dock::Top && !layout.is_hidden(key) && layout.dock(key, sides) == home
    }

    pub(super) fn fold_requested(
        &self, plugin: Option<&str>, by_user: impl FnOnce() -> bool,
        island: &mut Island, window: &mut Window, cx: &mut Context<Island>,
    ) {
        if !island.is_open() || plugin.is_some_and(|plugin| !self.accepts_request(plugin)) {
            return;
        }
        if !by_user() {
            if island.is_hidden() || self.sync_home_hold(island, cx) {
                return;
            }
            let active = island.active_page().and_then(|page| At::of(Point::IslandPage, page));
            if active.is_some_and(|at| self.held.borrow().contains(&at)) {
                return;
            }
        }
        island.fold(window, cx);
    }

    pub(super) fn open(&self, plugin: &str, page: &OpenTarget, by_user: bool, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let _guard = if page.is_bound() {
            let Some(kernel) = self.kernel() else { return };
            let Some(guard) = page.try_enter(&kernel, plugin, Point::IslandPage) else { return };
            Some(guard)
        } else {
            if !self.accepts_request(plugin) {
                return;
            }
            None
        };
        let key = convert::key(plugin, page.as_str());
        let by_user = by_user && !page.action_expired();
        if island.is_hidden() && !by_user {
            return log::debug!("plugins: {plugin} may not open an island that is switched off");
        }
        if by_user
            && (island.is_hidden() || island.is_behind())
            && let Some(show) = &*self.wanted.borrow()
        {
            show();
        }
        if by_user {
            island.open_at(Some(&key), OpenedBy::Shortcut, window, cx);
        } else {
            self.sync_home_hold(island, cx);
            if self.replaces_home_in_wing(&key, cx) {
                return;
            }
            if let Err(why) = island.jump(plugin, &key, Cause::Plugin, window, cx) {
                log::debug!("plugins: {plugin} may not open the island now: {why:?}");
            }
        }
    }

    pub(super) fn hold(&self, at: At, held: bool, island: &mut Island, cx: &mut Context<Island>) {
        if held && !self.accepts_request(&at.plugin) {
            return;
        }
        island.hold_page(&convert::key(&at.plugin, &at.surface.id), held, cx);
        if held {
            self.held.borrow_mut().insert(at);
        } else {
            self.held.borrow_mut().remove(&at);
        }
    }

    pub(super) fn release(&self, plugin: &str, island: &mut Island, cx: &mut Context<Island>) {
        let held: Vec<At> = self.held.borrow().iter().filter(|at| &*at.plugin == plugin).cloned().collect();
        for at in held {
            self.hold(at, false, island, cx);
        }
    }

    pub(super) fn retry(&self, plugin: String, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        let Some(request) = self.prepare_retry(&plugin) else { return };
        let name = self.retries.borrow().title(&plugin);
        let origin = retry::RetryOrigin {
            plugin,
            name,
            window: None,
        };
        self.submit_retry_for(kernel, origin, request, cx);
    }

    pub(super) fn submit_retry(
        plugin: String,
        request: impl Future<Output = Result<app_kernel::SwitchOutcome, app_kernel::SwitchError>> + Send + 'static,
        cx: &mut App,
    ) {
        cx.background_executor().spawn(async move {
            let result = request.await;
            retry::report(&plugin, &result);
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    mod queued;
    mod retry;

    use std::rc::Rc;

    use app_kernel::{News, Why};
    use app_kit::{Spec, Theme};
    use app_shell_core::{arbiter::desk::Desk, board::size::WidgetSize};
    use app_shell_ui::{Island, Room};
    use gpui::{TestAppContext, WindowHandle};
    use tokio::runtime::{Builder, Runtime};

    use super::{Bridge, HOME};
    use crate::{offer::fake::{World, quiet}, plugins::bridge::Msg};

    const PLUGIN: &str = "@a/page";
    const PAGE: &str = "@a/page#main";

    fn home(cx: &mut TestAppContext) -> (Runtime, World, Rc<Bridge>, WindowHandle<Island>) {
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = World::new();
            world.fakes.script("page", quiet);
            world.install(PLUGIN, "page", r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }]"#).await;
            world.up(PLUGIN).await;
            world
        });
        let (bridge, island) = show_home(cx, &world);
        (runtime, world, bridge, island)
    }

    fn show_home(cx: &mut TestAppContext, world: &World) -> (Rc<Bridge>, WindowHandle<Island>) {
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let (bridge, teller) = Bridge::new(true);
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        island.update(cx, |island, window, cx| bridge.begin_home(|_| {}, island, window, cx)).unwrap();
        cx.update(|cx| bridge.feed(island, cx));
        teller.ready(world.kernel.clone());
        cx.run_until_parked();
        island.update(cx, |island, window, cx| bridge.open_home(island, window, cx)).unwrap();
        cx.run_until_parked();
        (bridge, island)
    }

    fn open(by_user: bool) -> Msg {
        Msg::News(News::Open { plugin: PLUGIN.into(), page: "main".into(), by_user })
    }

    fn fold(by_user: bool) -> Msg {
        Msg::News(News::FoldRequested { plugin: Some(PLUGIN.into()), by_user })
    }

    #[gpui::test]
    fn background_requests_before_and_after_the_hold_leave_undo_intact(cx: &mut TestAppContext) {
        let (runtime, world, bridge, owner) = home(cx);
        let board = bridge.board().unwrap();
        owner.update(cx, |island, window, cx| {
            board.update(cx, |board, cx| {
                board.edit(true, cx);
                assert!(board.is_editing());
                board.add("clock", "time", Some(WidgetSize::S), cx).unwrap();
            });
            bridge.take(open(false), island, window, cx);
            bridge.take(fold(false), island, window, cx);
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), HOME);
        }).unwrap();
        cx.run_until_parked();
        owner.update(cx, |island, window, cx| {
            bridge.take(Msg::Editing(false), island, window, cx);
            bridge.take(fold(false), island, window, cx);
            bridge.take(open(false), island, window, cx);
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), HOME);
            board.update(cx, |board, cx| {
                assert!(board.is_editing());
                assert_eq!(board.layout().items.len(), 1);
                board.undo(cx);
                assert!(board.layout().items.is_empty());
                board.edit(false, cx);
            });
            bridge.take(Msg::Editing(true), island, window, cx);
            bridge.take(open(false), island, window, cx);
            assert_eq!(island.active_page().unwrap().as_ref(), PAGE);
            let hold = News::Hold { plugin: PLUGIN.into(), page: "main".into(), held: true };
            bridge.take(Msg::News(hold), island, window, cx);
            bridge.take(fold(false), island, window, cx);
            assert!(island.is_open());
            bridge.take(fold(true), island, window, cx);
            assert!(!island.is_open());
        }).unwrap();
        runtime.block_on(world.kernel.close());
    }

    #[gpui::test]
    fn explicit_actions_win_and_stale_edits_do_not_protect_another_page(cx: &mut TestAppContext) {
        let (runtime, world, bridge, owner) = home(cx);
        let board = bridge.board().unwrap();
        owner.update(cx, |island, window, cx| {
            board.update(cx, |board, cx| board.edit(true, cx));
            bridge.take(fold(false), island, window, cx);
            assert!(island.is_open());
            bridge.take(open(true), island, window, cx);
            assert_eq!(island.active_page().unwrap().as_ref(), PAGE);
            assert!(board.read(cx).is_editing());
            bridge.take(fold(false), island, window, cx);
            assert!(!island.is_open());
            bridge.take(fold(false), island, window, cx);
            bridge.open_home(island, window, cx);
            bridge.take(fold(true), island, window, cx);
            assert!(!island.is_open());
            bridge.open_home(island, window, cx);
            bridge.take(Msg::News(News::Fold), island, window, cx);
            assert!(!island.is_open());
        }).unwrap();
        cx.run_until_parked();
        runtime.block_on(world.kernel.turn_off(PLUGIN, Why::User)).unwrap();
        owner.update(cx, |island, window, cx| {
            bridge.open_home(island, window, cx);
            bridge.take(open(false), island, window, cx);
            bridge.take(fold(false), island, window, cx);
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_ref(), HOME);
        }).unwrap();
        runtime.block_on(world.kernel.close());
    }
}
