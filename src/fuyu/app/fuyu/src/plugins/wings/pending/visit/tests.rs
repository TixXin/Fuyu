use std::{cell::{Cell, RefCell}, rc::Rc};

use app_kernel::Patience;
use app_shell_core::{
    pages::layout::{Dock, PageLayout},
    place::Rect,
    tray::Deed,
    wing::{WingEdge::{self, Left, Right}, WingSettings},
};
use app_shell_ui::{
    Host, Island, PageEntry, Room,
    tray::TrayCard,
    wing::{Ground, Seen, SideWing, WingDeed, WingHost},
};
use fuyu_api::Point;
use gpui::{
    AnyElement, App, AppContext, Entity, IntoElement, Pixels, SharedString, Size,
    TestAppContext, Window, WindowHandle, div, px, size,
};
use tokio::runtime::Runtime;

use super::super::super::{At, Bridge, HOME, layout_tests::{NODE, RUST, plugins}};
use crate::offer::fake;

mod eligibility;

type Interruption = Box<dyn FnOnce(&mut App)>;

struct Gate {
    host: Rc<dyn WingHost>,
    before: RefCell<Option<Interruption>>,
    reports: Cell<usize>,
}

impl WingHost for Gate {
    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn seen(&self, key: &SharedString, room: Option<Size<Pixels>>, window: &mut Window, cx: &mut App) {
        if room.is_some() {
            self.reports.set(self.reports.get() + 1);
            if let Some(before) = self.before.take() {
                before(cx);
            }
        }
        self.host.seen(key, room, window, cx);
    }

    fn told(&self, edge: WingEdge, deed: WingDeed, cx: &mut App) {
        self.host.told(edge, deed, cx);
    }
}

struct Desk {
    bridge: Rc<Bridge>,
    tray: Entity<TrayCard>,
    island: WindowHandle<Island>,
    screen: Rc<RefCell<Seen>>,
    shows: Cell<usize>,
}

impl Desk {
    fn attach(&self, edge: WingEdge, cx: &mut App) -> Rc<Gate> {
        let mut gate = None;
        let screen = self.screen.clone();
        let wing = cx.new(|cx| {
            let host = Rc::new(Gate {
                host: self.bridge.wing_host(edge, cx),
                before: RefCell::default(),
                reports: Cell::default(),
            });
            gate = Some(host.clone());
            SideWing::seeing(Rc::new(move || screen.borrow().clone()), edge, host, cx)
        });
        self.bridge.wings.sides.borrow_mut().insert(edge, wing);
        gate.unwrap()
    }

    fn enable(&self, pinned: bool, cx: &mut App) {
        let mut settings = WingSettings::default();
        settings.left.on = true;
        settings.left.pinned = pinned;
        settings.right.on = true;
        self.bridge.set_wings(settings, cx);
    }

    fn wing(&self, edge: WingEdge) -> Entity<SideWing> {
        self.bridge.wings.sides.borrow()[&edge].clone()
    }

    fn row(&self, key: &str, cx: &App) -> Deed {
        self.tray.read(cx).state().pages.iter().find(|row| row.key == key).unwrap().deed()
    }

    fn deliver(&self, key: &str, island_on: bool, cx: &mut App) -> Option<Dock> {
        let deed = self.row(key, cx);
        self.island.update(cx, |island, window, cx| {
            self.bridge.open_tray_page(&deed, island_on, island, window, cx, |_, _, _| self.shows.set(self.shows.get() + 1))
        }).unwrap()
    }

    fn click(&self, key: &str, cx: &mut App) {
        assert_eq!(self.deliver(key, true, cx), Some(Dock::Left));
        assert!(self.wing(Left).read(cx).is_open());
        assert_eq!(self.wing(Left).read(cx).active().unwrap().key, key);
    }

    fn reveal(&self, cx: &mut TestAppContext) {
        let frame = Rect::new(0, 0, 1440, 900);
        self.screen.borrow_mut().screens.push(Ground { frame, work: frame, scale: 1.0 });
        cx.update(|cx| self.bridge.wing_screens_changed(cx));
        cx.run_until_parked();
    }

    #[track_caller]
    fn effects(&self, key: &str, published: bool) {
        let at = At::of(Point::IslandPage, key).unwrap();
        assert_eq!(self.bridge.active(&at), published, "visibility of {key}");
        assert_eq!(self.bridge.refresh.borrow().loading(&at), published, "render started for {key}");
        assert_eq!(self.bridge.wings.window_of(&at).is_some(), published, "owner of {key}");
        assert_eq!(self.shows.get(), 0);
    }
}

fn controlled(cx: &mut TestAppContext, run: impl FnOnce(&Desk, Rc<Gate>, Rc<Runtime>, &fake::World, &mut TestAppContext)) {
    let runtime = Rc::new(tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap());
    let world = runtime.block_on(plugins());
    let (bridge, _) = Bridge::new(true);
    bridge.kernel.replace(Some(world.kernel.clone()));
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let host = bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    let tray = cx.update(|cx| cx.new(|cx| TrayCard::headless(bridge.clone(), Vec::new(), (0, 0), cx)));
    let desk = Desk { bridge, tray, island, screen: Rc::default(), shows: Cell::default() };
    let left = cx.update(|cx| {
        let mut layout = PageLayout { order: vec![RUST.into(), NODE.into()], ..PageLayout::default() };
        layout.set_dock(RUST, Dock::Left);
        layout.set_dock(NODE, Dock::Left);
        desk.bridge.set_tray_layout(layout, cx);
        desk.bridge.set_tray(desk.tray.clone(), cx);
        let left = desk.attach(Left, cx);
        desk.attach(Right, cx);
        desk.enable(false, cx);
        left
    });
    run(&desk, left, runtime.clone(), &world, cx);
    assert_eq!(desk.shows.get(), 0);
    cx.update(|cx| {
        desk.bridge.set_wings(WingSettings::default(), cx);
        desk.bridge.tray_card.take();
    });
    cx.run_until_parked();
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn the_install_is_checked_even_after_the_drawer_has_recorded_seen(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, runtime, world, cx| {
        let original = world.kernel.plugins();
        let old = cx.update(|cx| {
            desk.click(RUST, cx);
            desk.row(RUST, cx)
        });
        world.fakes.script("replacement", fake::quiet);
        let folder = world.package("@b/rust", "1.0.0", "replacement", r#"
runtime = "node"
points = [{ kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } }]
"#);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        let kernel = world.kernel.clone();
        let installer = runtime.clone();
        gate.before.replace(Some(Box::new(move |_| {
            installer.block_on(kernel.install(folder, false, Patience::User)).unwrap();
        })));
        desk.reveal(cx);
        assert_eq!(gate.reports.get(), 1);
        desk.effects(RUST, false);
        desk.effects(NODE, false);
        assert!(!cx.read(|cx| desk.wing(Left).read(cx).is_open()));
        assert!(desk.bridge.wings.selections.borrow()[&Left].waiting.is_none());
        runtime.block_on(world.up("@b/rust"));
        cx.update(|cx| {
            assert_eq!(desk.row(RUST, cx), old);
            desk.bridge.sync_wings(cx);
            desk.bridge.sync_tray(cx);
            assert_ne!(desk.row(RUST, cx), old);
            desk.click(RUST, cx);
        });
        cx.run_until_parked();
        assert_eq!(gate.reports.get(), 2);
        desk.effects(RUST, true);
        drop(original);
    });
}

#[gpui::test]
fn a_retired_drawer_cannot_release_or_confirm_a_later_choice(cx: &mut TestAppContext) {
    controlled(cx, |desk, former, _, _, cx| {
        let old = cx.add_window(|_, _| app_render::Page::new(|_| {}));
        let kept = desk.wing(Left);
        let gate = cx.update(|cx| {
            desk.click(NODE, cx);
            desk.bridge.set_wings(WingSettings::default(), cx);
            let gate = desk.attach(Left, cx);
            desk.attach(Right, cx);
            desk.enable(false, cx);
            desk.click(NODE, cx);
            gate
        });
        assert_ne!(kept.entity_id(), desk.wing(Left).entity_id());
        old.update(cx, |_, window, cx| {
            for host in [&former.host, &gate.host] {
                let page = SharedString::from(NODE);
                host.seen(&page, Some(size(px(300.0), px(400.0))), window, cx);
                host.seen(&page, None, window, cx);
                host.window_lost(&page, window.window_handle(), cx);
            }
            assert!(desk.bridge.opens_beside(RUST, false, cx));
            assert_eq!(desk.wing(Left).read(cx).active().unwrap().key, NODE);
        }).unwrap();
        desk.effects(NODE, false);
        desk.reveal(cx);
        desk.effects(NODE, true);
        desk.effects(RUST, false);
    });
}

#[gpui::test]
fn a_pinned_first_page_rejected_before_seen_does_not_report_itself_as_a_fallback(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        cx.update(|cx| {
            desk.enable(true, cx);
            desk.click(RUST, cx);
        });
        let tray = desk.tray.clone();
        gate.before.replace(Some(Box::new(move |cx| {
            tray.update(cx, |tray, cx| tray.update_state(|state| state.pages.clear(), cx));
        })));
        desk.reveal(cx);
        assert!(gate.before.borrow().is_none());
        assert!(cx.read(|cx| desk.wing(Left).read(cx).is_open()));
        desk.effects(RUST, false);
        desk.effects(NODE, false);
        cx.update(|cx| {
            desk.bridge.sync_tray(cx);
            desk.click(RUST, cx);
        });
        cx.run_until_parked();
        desk.effects(RUST, true);
    });
}

#[gpui::test]
fn a_stale_copy_on_the_opposite_side_is_not_a_destination(cx: &mut TestAppContext) {
    controlled(cx, |desk, _, _, _, cx| {
        cx.update(|cx| {
            let left = desk.wing(Left);
            let right = desk.wing(Right);
            let entry = left.read(cx).active().unwrap().clone();
            right.update(cx, |wing, cx| wing.set_pages(vec![entry.clone()], Vec::new(), cx));
            left.update(cx, |wing, cx| wing.set_hidden(true, cx));
            assert!(right.read(cx).has(&entry.key));
            assert_eq!(desk.deliver(&entry.key, true, cx), None);
            assert!(!right.read(cx).is_open());
            left.update(cx, |wing, cx| wing.set_hidden(false, cx));
            desk.click(&entry.key, cx);
            assert!(!right.read(cx).is_open());
        });
        desk.reveal(cx);
        desk.effects(RUST, true);
        desk.effects(NODE, false);
    });
}

#[gpui::test]
fn an_explicit_same_page_request_outlives_a_withdrawn_tray_row(cx: &mut TestAppContext) {
    controlled(cx, |desk, _, _, _, cx| {
        cx.update(|cx| {
            desk.click(NODE, cx);
            desk.tray.update(cx, |tray, cx| tray.update_state(|state| state.pages.clear(), cx));
            assert!(desk.bridge.opens_beside(NODE, true, cx));
            assert!(desk.bridge.opens_beside(RUST, false, cx));
        });
        desk.reveal(cx);
        desk.effects(NODE, true);
        desk.effects(RUST, false);
    });
}

#[gpui::test]
fn a_confirmed_page_is_independent_of_further_tray_updates(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, runtime, world, cx| {
        cx.update(|cx| desk.click(RUST, cx));
        desk.reveal(cx);
        desk.effects(RUST, true);
        let old = cx.update(|cx| {
            desk.click(RUST, cx);
            desk.row(RUST, cx)
        });
        world.fakes.script("new", fake::quiet);
        let points = r#"points = [{ kind = "island.page/v2", id = "main", title = { zh = "换名", en = "Updated" } }]"#;
        runtime.block_on(world.install("@b/rust", "new", points));
        runtime.block_on(world.up("@b/rust"));
        cx.update(|cx| {
            desk.bridge.sync_wings(cx);
            desk.bridge.sync_tray(cx);
            assert_ne!(old, desk.row(RUST, cx));
        });
        cx.run_until_parked();
        assert!(cx.read(|cx| desk.wing(Left).read(cx).is_open()));
        assert_eq!(gate.reports.get(), 1);
        desk.effects(RUST, true);
    });
}

#[gpui::test]
fn a_second_click_during_the_first_report_must_confirm_itself(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        let deed = cx.update(|cx| {
            desk.click(RUST, cx);
            desk.row(RUST, cx)
        });
        let (island, bridge) = (desk.island, desk.bridge.clone());
        let next = Rc::downgrade(&gate);
        gate.before.replace(Some(Box::new(move |cx| {
            let accepted = island.update(cx, |island, window, cx| {
                bridge.open_tray_page(&deed, true, island, window, cx, |_, _, _| panic!("unexpected island"))
            }).unwrap();
            assert_eq!(accepted, Some(Dock::Left));
            next.upgrade().unwrap().before.replace(Some(Box::new(move |_| {
                let at = At::of(Point::IslandPage, RUST).unwrap();
                assert!(!bridge.active(&at));
                assert!(!bridge.refresh.borrow().loading(&at));
            })));
        })));
        desk.reveal(cx);
        assert_eq!(gate.reports.get(), 2);
        desk.effects(RUST, true);
    });
}

#[gpui::test]
fn hiding_and_restoring_the_wing_does_not_revive_a_pending_click(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        cx.update(|cx| {
            desk.click(RUST, cx);
            desk.wing(Left).update(cx, |wing, cx| {
                wing.set_hidden(true, cx);
                wing.set_hidden(false, cx);
            });
        });
        desk.reveal(cx);
        assert_eq!(gate.reports.get(), 0);
        desk.effects(RUST, false);
        assert!(cx.update(|cx| desk.bridge.opens_beside(NODE, false, cx)));
        cx.run_until_parked();
        desk.effects(NODE, true);
    });
}

#[gpui::test]
fn a_home_visit_needs_the_board_but_no_installed_plugin(cx: &mut TestAppContext) {
    controlled(cx, |desk, gate, _, _, cx| {
        desk.island.update(cx, |island, window, cx| {
            desk.bridge.begin_home(|_| {}, island, window, cx);
            let mut layout = PageLayout::default();
            layout.set_dock(HOME, Dock::Left);
            desk.bridge.set_tray_layout(layout, cx);
        }).unwrap();
        cx.update(|cx| desk.click(HOME, cx));
        desk.reveal(cx);
        assert_eq!(gate.reports.get(), 1);
        let home = At::of(Point::IslandPage, HOME).unwrap();
        assert!(desk.bridge.wings.window_of(&home).is_some());
        assert!(!desk.bridge.refresh.borrow().loading(&home));
        desk.effects(RUST, false);
        desk.effects(NODE, false);
    });
}
