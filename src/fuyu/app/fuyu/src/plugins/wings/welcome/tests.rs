use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering, time::Duration};

use app_kernel::Patience;
use app_shell_core::{
    open::session::OpenedBy,
    place::{Edge, Rect},
    settings::IslandSettings,
    wing::{WingEdge::{Left, Right}, WingSettings},
};
use app_shell_ui::{
    Deed, Host, Island, PageEntry, Room,
    board::welcome::Welcome,
    wing::{Ground, Seen, SideWing},
};
use fuyu_api::Point;
use gpui::{AnyElement, AppContext, Entity, IntoElement, Pixels, Size, TestAppContext, Window, WindowHandle, div};

use super::super::{At, Beside};
use super::{App, Bridge, Dock, HOME, PageLayout, WingEdge};
use crate::offer::fake;

const RUST: &str = "@one/rust#main";
const NODE: &str = "@two/node#main";
const NOTES: &str = "@two/node#notes";

fn with_pages(cx: &mut TestAppContext, run: impl FnOnce(&fake::World, &mut TestAppContext)) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("page", fake::quiet);
        world.fakes.node.store(true, Ordering::SeqCst);
        let points = r#"points = [
            { kind = "island.page/v2", id = "main", title = { zh = "首页", en = "Home" } },
            { kind = "island.page/v2", id = "notes", title = { zh = "首页", en = "Home" } },
        ]"#;
        world.install("@one/rust", "page", points).await;
        let folder = world.package("@two/node", "1.0.0", "page", &format!("runtime = \"node\"\n{points}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        world.up("@one/rust").await;
        world.up("@two/node").await;
        world
    });
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    run(&world, cx);
    runtime.block_on(world.kernel.close());
}

struct Routes {
    bridge: Rc<Bridge>,
    requests: RefCell<Vec<(String, bool)>>,
}

impl Host for Routes {
    fn opens_beside(&self, page: &str, by_user: bool, cx: &mut App) -> bool {
        self.requests.borrow_mut().push((page.to_owned(), by_user));
        self.bridge.opens_beside(page, by_user, cx)
    }

    fn page(&self, _: &PageEntry, _: Size<Pixels>, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
    fn told(&self, _: Deed, _: &mut App) {}
    fn utc_offset_minutes(&self) -> i32 { 0 }
}

struct Rig {
    bridge: Rc<Bridge>,
    owner: WindowHandle<Island>,
    routes: Rc<Routes>,
    desktop: Rc<RefCell<Seen>>,
}

impl Rig {
    fn new(world: &fake::World, cx: &mut TestAppContext, home: Dock, left: &str, right: &str) -> Self {
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let routes = Rc::new(Routes { bridge: bridge.clone(), requests: RefCell::default() });
        let host = routes.clone();
        let mut layout = PageLayout::default();
        layout.set_dock(HOME, home);
        layout.set_dock(left, Dock::Left);
        layout.set_dock(right, Dock::Right);
        cx.update(|cx| bridge.set_tray_layout(layout.clone(), cx));
        let owner = cx.add_window(move |_, _| {
            let settings = IslandSettings { layout, ..IslandSettings::default() };
            Island::new(host, settings, Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let desktop = Rc::new(RefCell::new(Seen::default()));
        owner.update(cx, |island, window, cx| {
            bridge.begin_home(|_| {}, island, window, cx);
            let mut settings = WingSettings::default();
            for edge in WingEdge::BOTH {
                settings.side_mut(edge).on = true;
                let eyes = desktop.clone();
                let host = Rc::new(Beside(Rc::downgrade(&bridge)));
                let wing = cx.new(|cx| SideWing::seeing(Rc::new(move || eyes.borrow().clone()), edge, host, cx));
                bridge.wings.sides.borrow_mut().insert(edge, wing);
            }
            bridge.set_wings(settings, cx);
            island.set_sides(bridge.wing_sides(), cx);
        }).unwrap();
        Self { bridge, owner, routes, desktop }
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

    fn click(&self, key: &str, cx: &mut App) {
        self.owner.update(cx, |island, window, cx| {
            island.open_at(Some(key), OpenedBy::Click, window, cx);
            assert!(!island.is_open());
        }).unwrap();
    }

    fn arrive(&self, card: Welcome, cx: &mut App) {
        self.bridge.receive_welcome(card, Some(self.owner), cx);
    }

    fn shown(&self, key: &str) -> bool {
        let at = At::of(Point::IslandPage, key).unwrap();
        self.bridge.wings.window_of(&at).is_some()
    }

    #[track_caller]
    fn expect(&self, edge: WingEdge, page: &str, open: bool, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.read(|cx| {
            let wing = self.wing(edge);
            let wing = wing.read(cx);
            assert_eq!(wing.active().unwrap().key.as_str(), page, "{edge:?}");
            assert_eq!(wing.is_open(), open, "{edge:?}");
            assert_eq!(self.bridge.wings.settings.borrow().side(edge).last_page.as_deref(), Some(page), "{edge:?}");
        });
    }

    #[track_caller]
    fn requests(&self, expected: &[(&str, bool)]) {
        let calls = self.routes.requests.borrow();
        let actual: Vec<_> = calls.iter().map(|(key, user)| (key.as_str(), *user)).collect();
        assert_eq!(actual.as_slice(), expected);
    }
}

#[gpui::test]
fn a_card_between_selection_and_seen_leaves_the_tray_target_and_keyboard_together(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        for (left, right) in [(RUST, NODE), (NODE, RUST)] {
            for (edge, key, card) in [(Left, left, Welcome::Hello), (Right, right, Welcome::Changes(vec!["更新".into()]))] {
                let rig = Rig::new(world, cx, edge.dock(), left, right);
                rig.screen(cx);
                let board = rig.bridge.board().unwrap();
                let delivered = cx.new(|cx| {
                    cx.observe(&board, |changed: &mut bool, _, _| *changed = true).detach();
                    false
                });
                cx.update(|cx| {
                    rig.click(key, cx);
                    let wing = rig.wing(edge);
                    let wing = wing.read(cx);
                    assert!(wing.is_open() && wing.has(HOME));
                    assert_eq!(wing.active().unwrap().key.as_str(), key);
                    assert_eq!(wing.active().unwrap().title, rig.bridge.home_entry().title);
                    assert!(!rig.shown(key));
                    rig.arrive(card, cx);
                });
                rig.expect(edge, key, true, cx);
                assert!(rig.shown(key) && !rig.shown(HOME));
                assert!(cx.read(|cx| *delivered.read(cx)));
                rig.requests(&[(key, true)]);
                cx.update(|cx| rig.click(HOME, cx));
                rig.expect(edge, HOME, true, cx);
                assert!(rig.shown(HOME) && !rig.shown(key));
                rig.requests(&[(key, true), (HOME, true)]);
            }
        }
    });
}

#[gpui::test]
fn the_last_tray_click_wins_even_when_it_already_chose_home(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        for last in [NOTES, HOME] {
            let rig = Rig::new(world, cx, Dock::Right, RUST, NODE);
            cx.update(|cx| {
                let mut layout = rig.bridge.tray_layout.borrow().clone();
                layout.set_dock(NOTES, Dock::Right);
                rig.bridge.set_tray_layout(layout, cx);
                rig.click(NODE, cx);
                rig.click(last, cx);
                assert!(!rig.shown(last));
                rig.arrive(Welcome::Hello, cx);
            });
            rig.expect(Right, last, true, cx);
            rig.requests(&[(NODE, true), (last, true)]);
        }
    });
}

#[gpui::test]
fn closing_after_a_blocked_card_does_not_retry_it_or_rearm_translations(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        let rig = Rig::new(world, cx, Dock::Left, RUST, NODE);
        cx.update(|cx| {
            rig.click(RUST, cx);
            rig.arrive(Welcome::Changes(vec!["更新".into()]), cx);
            rig.wing(Left).update(cx, SideWing::close);
        });
        rig.expect(Left, RUST, false, cx);
        cx.update(|cx| rig.arrive(Welcome::Changes(vec!["Update".into()]), cx));
        rig.expect(Left, RUST, false, cx);
        rig.requests(&[(RUST, true)]);
    });
}

#[gpui::test]
fn a_closed_last_page_and_an_open_opposite_wing_allow_a_passive_reveal(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        let rig = Rig::new(world, cx, Dock::Right, RUST, NODE);
        cx.update(|cx| {
            rig.click(NODE, cx);
            rig.wing(Right).update(cx, SideWing::close);
            rig.click(RUST, cx);
        });
        rig.expect(Right, NODE, false, cx);
        cx.update(|cx| rig.arrive(Welcome::Hello, cx));
        rig.expect(Right, HOME, true, cx);
        rig.expect(Left, RUST, true, cx);
        rig.requests(&[(NODE, true), (RUST, true), (HOME, false)]);
    });
}

#[gpui::test]
fn a_reported_page_blocks_until_the_drawer_closes_even_if_the_hide_report_is_late(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        for close in [false, true] {
            let rig = Rig::new(world, cx, Dock::Right, RUST, NODE);
            rig.screen(cx);
            cx.update(|cx| rig.click(NODE, cx));
            rig.expect(Right, NODE, true, cx);
            cx.update(|cx| {
                if close {
                    rig.wing(Right).update(cx, SideWing::close);
                }
                assert!(rig.shown(NODE));
                rig.arrive(Welcome::Hello, cx);
            });
            if close {
                rig.expect(Right, HOME, true, cx);
                assert!(rig.shown(HOME) && !rig.shown(NODE));
                rig.requests(&[(NODE, true), (HOME, false)]);
            } else {
                rig.expect(Right, NODE, true, cx);
                assert!(rig.shown(NODE) && !rig.shown(HOME));
                rig.requests(&[(NODE, true)]);
            }
        }
    });
}

#[gpui::test]
fn moving_home_to_the_idle_side_does_not_move_the_tray_selection(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        let rig = Rig::new(world, cx, Dock::Left, NODE, RUST);
        cx.update(|cx| rig.click(NODE, cx));
        rig.expect(Left, NODE, true, cx);
        cx.update(|cx| {
            let mut layout = rig.bridge.tray_layout.borrow().clone();
            layout.set_dock(HOME, Dock::Right);
            rig.bridge.set_tray_layout(layout, cx);
            rig.arrive(Welcome::Changes(vec!["更新".into()]), cx);
        });
        rig.expect(Left, NODE, true, cx);
        rig.expect(Right, HOME, true, cx);
        rig.requests(&[(NODE, true), (HOME, false)]);
    });
}

#[gpui::test]
fn home_on_top_ignores_the_wing_even_when_the_saved_dock_is_left(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        for dock in [Dock::Top, Dock::Left] {
            let rig = Rig::new(world, cx, dock, RUST, NODE);
            rig.screen(cx);
            cx.update(|cx| rig.click(RUST, cx));
            rig.expect(Left, RUST, true, cx);
            let left = rig.wing(Left);
            cx.update(|cx| {
                if dock == Dock::Left {
                    rig.bridge.look_at_wings(Some(Edge::Left), &[], Duration::ZERO, cx);
                    rig.owner.update(cx, |island, _, cx| island.set_sides(rig.bridge.wing_sides(), cx)).unwrap();
                }
                assert!(rig.shown(RUST));
                rig.arrive(Welcome::Hello, cx);
            });
            cx.run_until_parked();
            rig.owner.update(cx, |island, _, cx| {
                assert!(island.is_open());
                assert_eq!(island.active_page().unwrap().as_str(), HOME);
                assert_eq!(left.read(cx).is_open(), dock == Dock::Top);
                assert_eq!(rig.bridge.wings.settings.borrow().left.last_page.as_deref(), Some(RUST));
            }).unwrap();
            rig.requests(&[(RUST, true), (HOME, false)]);
        }
    });
}

#[gpui::test]
fn an_idle_drawer_cannot_reveal_home_while_the_board_is_being_edited(cx: &mut TestAppContext) {
    with_pages(cx, |world, cx| {
        let rig = Rig::new(world, cx, Dock::Left, RUST, NODE);
        let board = rig.bridge.board().unwrap();
        cx.update(|cx| {
            rig.click(RUST, cx);
            rig.wing(Left).update(cx, SideWing::close);
            board.update(cx, |board, cx| {
                board.set_shown(true, cx);
                board.edit(true, cx);
            });
            rig.arrive(Welcome::Hello, cx);
            assert!(board.read(cx).is_editing());
        });
        rig.expect(Left, RUST, false, cx);
        rig.requests(&[(RUST, true)]);
    });
}
