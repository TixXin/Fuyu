use std::{cell::RefCell, rc::Rc};

use app_kernel::News;
use app_shell_core::{
    arbiter::attention::Cause,
    open::session::OpenedBy,
    pages::layout::{Dock, PageLayout},
    place::Rect,
    settings::IslandSettings,
    wing::{WingEdge::{self, Left, Right}, WingSettings},
};
use app_shell_ui::{
    Deed, Host, Island, PageEntry, Room, Standing,
    wing::{Ground, Seen, SideWing, WingDeed, WingHost},
};
use fuyu_api::Point;
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, IntoElement, Pixels, SharedString, Size,
    TestAppContext, Window, WindowHandle, div, px, size,
};

use super::super::{At, Bridge, HOME, layout_tests::{NODE, RUST, plugins}};
use crate::{offer::fake, plugins::bridge::Msg};

mod input;

struct Routes {
    bridge: Rc<Bridge>,
    calls: RefCell<Vec<(String, bool)>>,
}

impl Host for Routes {
    fn opens_beside(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        self.calls.borrow_mut().push((page.to_owned(), by_user));
        self.bridge.opens_beside(page, by_user, cx)
    }

    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
    fn told(&self, _: Deed, _: &mut App) {}
    fn utc_offset_minutes(&self) -> i32 { 0 }
}

struct Rig {
    bridge: Rc<Bridge>,
    routes: Rc<Routes>,
    island: WindowHandle<Island>,
    desktop: Rc<RefCell<Seen>>,
    left: Rc<dyn WingHost>,
    right: Rc<dyn WingHost>,
}

fn attach(bridge: &Bridge, desktop: Rc<RefCell<Seen>>, edge: WingEdge, cx: &mut App) -> Rc<dyn WingHost> {
    let mut host = None;
    let wing = cx.new(|cx| {
        let attached = bridge.wing_host(edge, cx);
        host = Some(attached.clone());
        SideWing::seeing(Rc::new(move || desktop.borrow().clone()), edge, attached, cx)
    });
    bridge.wings.sides.borrow_mut().insert(edge, wing);
    host.unwrap()
}

impl Rig {
    fn new(world: &fake::World, cx: &mut TestAppContext) -> Self {
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let routes = Rc::new(Routes { bridge: bridge.clone(), calls: RefCell::default() });
        let mut layout = PageLayout::default();
        for key in [RUST, NODE, HOME] {
            layout.set_dock(key, Dock::Left);
        }
        let settings = IslandSettings { layout: layout.clone(), ..IslandSettings::default() };
        let host = routes.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, settings, Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let desktop = Rc::new(RefCell::new(Seen::default()));
        let (left, right) = island.update(cx, |island, window, cx| {
            bridge.begin_home(|_| {}, island, window, cx);
            bridge.set_tray_layout(layout, cx);
            let left = attach(&bridge, desktop.clone(), Left, cx);
            let right = attach(&bridge, desktop.clone(), Right, cx);
            let mut settings = WingSettings::default();
            settings.left.on = true;
            settings.right.on = true;
            bridge.set_wings(settings, cx);
            bridge.book(island, cx);
            (left, right)
        }).unwrap();
        Self { bridge, routes, island, desktop, left, right }
    }

    fn wing(&self, edge: WingEdge) -> Entity<SideWing> {
        self.bridge.wings.sides.borrow()[&edge].clone()
    }

    fn screen(&self, cx: &mut TestAppContext) {
        let frame = Rect::new(0, 0, 1440, 900);
        self.desktop.borrow_mut().screens.push(Ground { frame, work: frame, scale: 1.0 });
        cx.update(|cx| self.bridge.wing_screens_changed(cx));
        cx.run_until_parked();
    }

    fn shown(&self, page: &str) -> Option<AnyWindowHandle> {
        self.bridge.wings.window_of(&At::of(Point::IslandPage, page).unwrap())
    }

    fn click(&self, key: &str, cx: &mut App) {
        self.island.update(cx, |island, window, cx| {
            island.open_at(Some(key), OpenedBy::Click, window, cx);
            assert!(!island.is_open());
        }).unwrap();
        assert_eq!(self.routes.calls.take(), [(key.to_owned(), true)]);
    }

    fn ask(&self, key: &str, by_user: bool, cx: &mut App) {
        let (plugin, page) = key.split_once('#').unwrap();
        let news = News::Open { plugin: plugin.into(), page: page.into(), by_user };
        self.island.update(cx, |island, window, cx| {
            self.bridge.take(Msg::News(news), island, window, cx);
            assert!(!island.is_open(), "{key} fell back to the island");
        }).unwrap();
        assert_eq!(self.routes.calls.take(), [(key.to_owned(), by_user)]);
    }

    #[track_caller]
    fn expect(&self, edge: WingEdge, key: &str, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.read(|cx| {
            let wing = self.wing(edge);
            let wing = wing.read(cx);
            assert!(wing.is_open());
            assert_eq!(wing.active().unwrap().key.as_str(), key);
            assert_eq!(self.bridge.wings.settings.borrow().side(edge).last_page.as_deref(), Some(key));
        });
    }
}

fn with_plugins(cx: &mut TestAppContext, run: impl FnOnce(&fake::World, &tokio::runtime::Runtime, &mut TestAppContext)) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(plugins());
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    run(&world, &runtime, cx);
    runtime.block_on(world.kernel.close());
}

fn both(cx: &mut TestAppContext, run: impl Fn(&Rig, &str, &str, &mut TestAppContext)) {
    with_plugins(cx, |world, _, cx| {
        for (first, other) in [(RUST, NODE), (NODE, RUST)] {
            let rig = Rig::new(world, cx);
            run(&rig, first, other, cx);
        }
    });
}

#[gpui::test]
fn a_passive_namesake_cannot_borrow_the_tray_selection_before_seen(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        rig.screen(cx);
        cx.update(|cx| {
            rig.click(first, cx);
            let left = rig.wing(Left);
            assert_eq!(left.read(cx).active().unwrap().title.as_str(), "主页");
            assert!(rig.shown(first).is_none());
            rig.ask(other, false, cx);
            assert_eq!(left.read(cx).active().unwrap().key.as_str(), first);
            rig.ask(first, false, cx);
            rig.click(first, cx);
            assert!(rig.bridge.opens_beside(other, false, cx));
        });
        rig.expect(Left, first, cx);
        assert!(rig.shown(first).is_some() && rig.shown(other).is_none());
        cx.update(|cx| rig.ask(other, false, cx));
        rig.expect(Left, other, cx);
        assert!(rig.shown(first).is_none() && rig.shown(other).is_some());
    });
}

#[gpui::test]
fn a_held_island_gets_a_handled_reply_and_keeps_its_own_page(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        rig.island.update(cx, |island, window, cx| {
            let mut layout = rig.bridge.tray_layout.borrow().clone();
            layout.set_dock(HOME, Dock::Top);
            rig.bridge.set_tray_layout(layout.clone(), cx);
            island.set_settings(IslandSettings { layout, ..IslandSettings::default() }, cx);
            island.open_at(Some(HOME), OpenedBy::Click, window, cx);
            island.hold_page(HOME, true, cx);
            island.open_at(Some(first), OpenedBy::Click, window, cx);
            let (plugin, _) = other.split_once('#').unwrap();
            island.jump(plugin, other, Cause::Plugin, window, cx).unwrap();
            assert!(island.is_open());
            assert_eq!(island.active_page().unwrap().as_str(), HOME);
        }).unwrap();
        assert_eq!(rig.routes.calls.take(), [(HOME.to_owned(), true), (first.to_owned(), true), (other.to_owned(), false)]);
        rig.expect(Left, first, cx);
    });
}

#[gpui::test]
fn explicit_changes_and_home_win_while_the_drawer_is_pending(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        cx.update(|cx| {
            rig.click(first, cx);
            rig.ask(other, true, cx);
            rig.ask(first, false, cx);
        });
        rig.expect(Left, other, cx);
        cx.update(|cx| {
            rig.click(HOME, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, HOME, cx);
        rig.screen(cx);
        assert!(rig.shown(HOME).is_some());
        cx.update(|cx| rig.ask(first, false, cx));
        rig.expect(Left, first, cx);
    });
}

#[gpui::test]
fn the_other_side_and_an_open_default_page_do_not_block_requests(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        cx.update(|cx| {
            let mut layout = rig.bridge.tray_layout.borrow().clone();
            layout.set_dock(other, Dock::Right);
            layout.set_dock(HOME, Dock::Right);
            rig.bridge.set_tray_layout(layout, cx);
            let mut settings = rig.bridge.wings.settings.borrow().clone();
            settings.right.pinned = true;
            settings.right.last_page = Some(HOME.into());
            rig.bridge.set_wings(settings, cx);
            let right = rig.wing(Right);
            assert!(right.read(cx).is_open());
            assert_eq!(right.read(cx).active().unwrap().key.as_str(), HOME);
            rig.click(first, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, first, cx);
        rig.expect(Right, other, cx);
        cx.update(|cx| {
            assert!(rig.bridge.opens_beside(HOME, false, cx));
            rig.ask(other, false, cx);
        });
        rig.expect(Right, other, cx);
    });
}

#[gpui::test]
fn closing_or_removing_a_choice_does_not_protect_the_fallback(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        cx.update(|cx| {
            rig.click(first, cx);
            rig.wing(Left).update(cx, SideWing::close);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
        cx.update(|cx| rig.click(first, cx));
        rig.expect(Left, first, cx);
        cx.update(|cx| {
            let original = rig.bridge.tray_layout.borrow().clone();
            let mut hidden = original.clone();
            hidden.set_hidden(first, true);
            rig.bridge.set_tray_layout(hidden, cx);
            assert!(!rig.bridge.opens_beside(first, false, cx));
            rig.bridge.set_tray_layout(original, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn pinning_after_close_does_not_turn_the_old_choice_back_into_a_request(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        cx.update(|cx| rig.click(first, cx));
        rig.expect(Left, first, cx);
        cx.update(|cx| {
            rig.wing(Left).update(cx, SideWing::close);
            let mut settings = rig.bridge.wings.settings.borrow().clone();
            settings.left.pinned = true;
            rig.bridge.set_wings(settings, cx);
            assert!(rig.wing(Left).read(cx).is_open());
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn starting_can_still_report_but_a_broken_page_does_not_hold_the_wing(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        let wing = rig.wing(Left);
        let change = |standing, cx: &mut App| {
            let mut pages = [first, other].map(|key| {
                let mut page = super::super::tests::page(key);
                page.plugin = key.split_once('#').unwrap().0.to_owned().into();
                page
            });
            pages[0].standing = standing;
            wing.update(cx, |wing, cx| wing.set_pages(pages.into(), Vec::new(), cx));
        };
        cx.update(|cx| {
            change(Standing::Starting, cx);
            rig.click(first, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, first, cx);
        cx.update(|cx| {
            change(Standing::Stuck, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn only_explicit_requests_forward_a_keyboard_request(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        cx.update(|cx| {
            let wing = rig.wing(Left);
            let wings = &rig.bridge.wings;
            let request = wings.request(Left, &wing, first, true, cx).unwrap();
            assert!(request.keyboard);
            wing.update(cx, |wing, cx| wing.open_page(&request.page, request.keyboard, cx));
            assert!(wings.request(Left, &wing, other, false, cx).is_none());
            let same = wings.request(Left, &wing, first, false, cx).unwrap();
            assert_eq!(same.page.as_str(), first);
            assert!(!same.keyboard);
            assert!(wings.request(Left, &wing, other, false, cx).is_none());
            assert!(wings.request(Left, &wing, first, true, cx).unwrap().keyboard);
        });
        rig.expect(Left, first, cx);
        rig.screen(cx);
        cx.update(|cx| {
            let next = rig.bridge.wings.request(Left, &rig.wing(Left), other, false, cx).unwrap();
            assert_eq!(next.page.as_str(), other);
            assert!(!next.keyboard);
        });
    });
}

#[gpui::test]
fn a_b_a_ignores_late_b_and_a_hide_then_allows_switches_after_arrival(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        cx.update(|cx| {
            rig.click(first, cx);
            rig.click(other, cx);
            rig.click(first, cx);
        });
        rig.expect(Left, first, cx);
        old.update(cx, |_, window, cx| {
            let first = SharedString::from(first.to_owned());
            let other = SharedString::from(other.to_owned());
            rig.left.seen(&other, Some(size(px(360.0), px(400.0))), window, cx);
            rig.left.seen(&first, None, window, cx);
            rig.left.window_lost(&first, window.window_handle(), cx);
            let mut stale = rig.bridge.wings.settings.borrow().clone();
            stale.left.last_page = Some(other.to_string());
            rig.left.told(Left, WingDeed::Changed(Box::new(stale)), cx);
            rig.ask(&other, false, cx);
        }).unwrap();
        assert!(rig.shown(other).is_none());
        rig.expect(Left, first, cx);
        rig.screen(cx);
        assert!(rig.shown(first).is_some());
        cx.update(|cx| {
            let mut stale = rig.bridge.wings.settings.borrow().clone();
            stale.left.last_page = Some(other.to_owned());
            rig.left.told(Left, WingDeed::Changed(Box::new(stale)), cx);
            assert_eq!(rig.bridge.wings.settings.borrow().left.last_page.as_deref(), Some(first));
            rig.click(first, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn an_old_host_cannot_confirm_the_same_key_on_a_rebuilt_side(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        cx.update(|cx| rig.click(first, cx));
        rig.expect(Left, first, cx);
        let previous = rig.wing(Left);
        cx.update(|cx| {
            let mut settings = rig.bridge.wings.settings.borrow().clone();
            settings.left.on = false;
            rig.bridge.set_wings(settings.clone(), cx);
            assert!(!rig.bridge.opens_beside(first, false, cx));
            attach(&rig.bridge, rig.desktop.clone(), Left, cx);
            settings.left.on = true;
            rig.bridge.set_wings(settings, cx);
            assert_ne!(previous.entity_id(), rig.wing(Left).entity_id());
            rig.click(first, cx);
        });
        old.update(cx, |_, window, cx| {
            let key = SharedString::from(first.to_owned());
            rig.left.seen(&key, Some(size(px(350.0), px(510.0))), window, cx);
            rig.left.window_lost(&key, window.window_handle(), cx);
            rig.left.told(Left, WingDeed::Changed(Box::default()), cx);
            rig.ask(other, false, cx);
        }).unwrap();
        assert!(rig.shown(first).is_none());
        rig.expect(Left, first, cx);
        rig.screen(cx);
        let new = rig.shown(first).unwrap();
        cx.update(|cx| {
            rig.left.window_lost(&first.to_owned().into(), old.into(), cx);
            assert_eq!(rig.shown(first), Some(new));
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn moving_the_page_does_not_move_a_pending_choice_or_accept_the_old_side(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        cx.update(|cx| rig.click(first, cx));
        rig.expect(Left, first, cx);
        cx.update(|cx| {
            let mut layout = rig.bridge.tray_layout.borrow().clone();
            layout.set_dock(first, Dock::Right);
            rig.bridge.set_tray_layout(layout, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
        cx.update(|cx| {
            let mut layout = rig.bridge.tray_layout.borrow().clone();
            layout.set_dock(other, Dock::Right);
            rig.bridge.set_tray_layout(layout, cx);
            rig.click(first, cx);
        });
        old.update(cx, |_, window, cx| {
            rig.left.seen(&first.to_owned().into(), Some(size(px(320.0), px(410.0))), window, cx);
            rig.ask(other, false, cx);
        }).unwrap();
        assert!(rig.shown(first).is_none());
        rig.expect(Right, first, cx);
        rig.screen(cx);
        assert!(rig.shown(first).is_some());
    });
}

#[gpui::test]
fn a_report_from_the_last_lost_window_cannot_confirm_a_reopen(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        let key = SharedString::from(first.to_owned());
        cx.update(|cx| rig.click(first, cx));
        old.update(cx, |_, window, cx| {
            let room = size(px(360.0), px(410.0));
            rig.left.seen(&key, Some(room), window, cx);
            assert_eq!(rig.shown(first), Some(window.window_handle()));
            rig.left.window_lost(&key, window.window_handle(), cx);
            rig.click(first, cx);
            rig.left.seen(&key, Some(room), window, cx);
            assert!(rig.shown(first).is_none());
            rig.ask(other, false, cx);
        }).unwrap();
        rig.expect(Left, first, cx);
        rig.screen(cx);
        let old: AnyWindowHandle = old.into();
        assert_ne!(rig.shown(first).unwrap(), old);
        cx.update(|cx| rig.ask(other, false, cx));
        rig.expect(Left, other, cx);
    });
}

#[gpui::test]
fn a_lost_drawer_cannot_release_the_next_request_on_the_same_wing(cx: &mut TestAppContext) {
    both(cx, |rig, first, other, cx| {
        rig.screen(cx);
        cx.update(|cx| rig.click(first, cx));
        rig.expect(Left, first, cx);
        let old = rig.shown(first).unwrap();
        old.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        assert!(rig.shown(first).is_none());
        cx.update(|cx| {
            rig.click(first, cx);
            rig.left.window_lost(&first.to_owned().into(), old, cx);
            rig.ask(other, false, cx);
        });
        rig.expect(Left, first, cx);
        let current = rig.shown(first).unwrap();
        assert_ne!(current, old);
        cx.update(|cx| {
            rig.left.window_lost(&first.to_owned().into(), old, cx);
            assert_eq!(rig.shown(first), Some(current));
            rig.ask(other, false, cx);
        });
        rig.expect(Left, other, cx);
    });
}
