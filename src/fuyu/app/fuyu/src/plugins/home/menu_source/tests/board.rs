use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

use app_kernel::{Patience, Plugin, Preferences, Status, Why};
use app_kit::{Lang, Motion, Spec, Theme};
use app_shell_core::board::{layout::{Layout, Setting}, size::WidgetSize};
use app_shell_ui::board::{Board, BoardDeed, BoardHost, Piece};
use fuyu_api::PluginRuntime;
use gpui::{
    AnyElement, App, Entity, Focusable, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    Pixels, PlatformInput, Point, Role, TestAppContext, VisualTestContext, Window,
    accesskit::Node, div, point, px, size,
};
use tokio::{runtime::{Builder, Runtime}, sync::oneshot};

use super::{CLOCK, FIRST, PAIR, SECOND, World, fake, install, pair};
use crate::plugins::home::{Bridge, Home, save};

#[derive(Default)]
struct Heard(RefCell<Vec<BoardDeed>>);

impl BoardHost for Heard {
    fn widget(&self, _: &Piece, _: &mut Window, _: &mut App) -> AnyElement {
        div().into_any_element()
    }

    fn told(&self, deed: BoardDeed, _: &mut App) {
        if !matches!(deed, BoardDeed::Showing(_)) {
            self.0.borrow_mut().push(deed);
        }
    }
}

fn two_cards() -> Layout {
    let mut layout = Layout::default();
    for (id, _) in PAIR {
        layout.add(id, CLOCK, WidgetSize::S).unwrap();
    }
    layout
}

struct Rig<'a> {
    world: World,
    runtime: Runtime,
    bridge: Rc<Bridge>,
    board: Entity<Board>,
    heard: Rc<Heard>,
    view: &'a mut VisualTestContext,
}

impl<'a> Rig<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(pair());
        cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let heard = Rc::new(Heard::default());
        let host = heard.clone();
        let (board, view) = cx.add_window_view(move |window, cx| {
            let mut board = Board::new(host, two_cards(), window, cx);
            board.set_room(size(760.0, 250.0), cx);
            board
        });
        let store = Preferences::open(world.home.path().join("home.json")).0;
        let mut save = save::State::new(board.entity_id(), super::super::super::PART);
        view.update(|_, cx| save.start(store, &bridge, cx));
        bridge.home.replace(Some(Home {
            board: board.clone(),
            _owner: Arc::new(()),
            save,
            old: None,
            chosen: true,
            seen: true,
            may_open_welcome: false,
            steps: None,
        }));
        view.simulate_resize(size(px(1000.0), px(700.0)));
        view.simulate_accessibility_activation();
        let mut rig = Self { world, runtime, bridge, board, heard, view };
        rig.refresh();
        rig.view.update(|window, cx| {
            rig.board.update(cx, |board, cx| board.edit(true, cx));
            window.focus(&rig.board.read(cx).focus_handle(cx), cx);
        });
        rig.redraw();
        rig.view.executor().advance_clock(Motion::STANDARD.base + Motion::STANDARD.medium);
        rig.redraw();
        rig.expect(&two_cards(), true, &[BoardDeed::Editing(true)]);
        rig
    }

    fn replace(&self, index: usize, script: &str) {
        let (id, runtime) = PAIR[index];
        self.runtime.block_on(install(&self.world, id, runtime, script, CLOCK));
    }

    fn furnish(&mut self, plugins: &[Plugin]) {
        self.view.update(|_, cx| {
            self.bridge.furnish(&self.world.kernel, plugins, &mut Vec::new(), &mut Vec::new(), cx);
        });
        self.redraw();
    }

    fn refresh(&mut self) {
        self.furnish(&self.world.kernel.plugins());
    }

    fn redraw(&mut self) {
        self.view.update(|window, _| window.refresh());
        self.view.run_until_parked();
    }

    fn middle(&mut self, find: impl Fn(&Node) -> bool) -> Point<Pixels> {
        self.redraw();
        self.view.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let (_, node) = tree.nodes.iter().find(|(_, node)| find(node)).expect("visible target");
            let rect = node.bounds().unwrap();
            let scale = 2.0 * f64::from(window.scale_factor());
            point(px(((rect.x0 + rect.x1) / scale) as f32), px(((rect.y0 + rect.y1) / scale) as f32))
        })
    }

    fn card(&mut self, index: usize) -> Point<Pixels> {
        self.middle(|node| node.role() == Role::ListItem && node.position_in_set() == Some(index))
    }

    fn right(&mut self, index: usize) {
        let at = self.card(index);
        self.view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        self.view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        self.redraw();
    }

    fn item(&mut self, label: &str, enabled: bool) -> Point<Pixels> {
        self.middle(|node| {
            if node.role() != Role::MenuItem || node.label() != Some(label) {
                return false;
            }
            assert_eq!(node.is_disabled(), !enabled, "{label}");
            true
        })
    }

    fn click(&mut self, at: Point<Pixels>) {
        self.view.simulate_click(at, Modifiers::default());
        self.redraw();
    }

    fn pick(&mut self, label: &str) {
        let at = self.item(label, true);
        self.click(at);
    }

    fn keys(&mut self, keys: &str) {
        self.view.simulate_keystrokes(keys);
        self.redraw();
    }

    fn expect(&mut self, layout: &Layout, editing: bool, deeds: &[BoardDeed]) {
        self.view.run_until_parked();
        self.view.update(|_, cx| {
            let board = self.board.read(cx);
            assert_eq!(board.layout(), layout);
            assert_eq!(board.is_editing(), editing);
        });
        assert_eq!(self.heard.0.take().as_slice(), deeds);
    }

    fn close(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn replacement_after_open_blocks_the_pick_before_any_notification(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    for index in 0..PAIR.len() {
        rig.right(index);
        let remove = rig.item("Remove", true);
        rig.replace(index, "same-version");
        rig.click(remove);
        rig.expect(&two_cards(), true, &[]);

        rig.right(index);
        rig.item("Remove", false);
        rig.item("Widget settings", false);
        rig.keys("escape");
        rig.refresh();
        rig.right(index);
        rig.pick("Widget settings");
        let id = (index + 1).to_string().into();
        rig.expect(&two_cards(), true, &[BoardDeed::Settings { id }]);
    }
    rig.close();
}

#[gpui::test]
fn switching_runtime_cannot_redirect_settings_outside_editing(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    rig.keys("escape");
    rig.expect(&two_cards(), false, &[BoardDeed::Editing(false)]);
    for (index, id, next) in [(0, FIRST, PluginRuntime::Node), (1, SECOND, PluginRuntime::Rust)] {
        rig.right(index);
        let settings = rig.item("Widget settings", true);
        rig.runtime.block_on(rig.world.kernel.uninstall(id, true)).unwrap();
        rig.runtime.block_on(install(&rig.world, id, next, "switched", CLOCK));
        rig.click(settings);
        rig.expect(&two_cards(), false, &[]);
        rig.refresh();
        rig.right(index);
        rig.pick("Widget settings");
        let id = (index + 1).to_string().into();
        rig.expect(&two_cards(), false, &[BoardDeed::Settings { id }]);
    }
    rig.close();
}

#[gpui::test]
fn settings_cannot_run_during_an_update_even_if_the_original_package_returns(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    rig.right(0);
    let settings = rig.item("Widget settings", true);
    let (entered, waiting) = oneshot::channel();
    let (finish, resume) = oneshot::channel();
    *fake::lock(&rig.world.fakes.stopping) = Some(Box::pin(async move {
        entered.send(()).unwrap();
        resume.await.unwrap();
    }));
    rig.world.fakes.script("bad", || fake::plain(&[], |_, _| fake::crash()));
    let folder = rig.world.package(FIRST, "1.0.0", "bad", "");
    let kernel = rig.world.kernel.clone();
    let update = rig.runtime.spawn(async move { kernel.install(folder, false, Patience::User).await });
    rig.runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), waiting).await.unwrap().unwrap();
    });
    assert_eq!(rig.world.kernel.status(FIRST), Some(Status::Updating));
    rig.click(settings);
    rig.expect(&two_cards(), true, &[]);
    rig.refresh();
    rig.right(0);
    rig.item("Remove", false);
    finish.send(()).unwrap();
    rig.runtime.block_on(update).unwrap().unwrap_err();
    rig.runtime.block_on(rig.world.up(FIRST));
    rig.refresh();
    rig.item("Remove", false);
    rig.keys("escape");
    rig.right(0);
    rig.pick("Widget settings");
    rig.expect(&two_cards(), true, &[BoardDeed::Settings { id: "1".into() }]);
    rig.close();
}

#[gpui::test]
fn neither_a_late_snapshot_nor_an_unpainted_list_can_claim_the_previous_card(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let old = rig.world.kernel.plugins();
    rig.replace(0, "before-capture");
    rig.furnish(&old);
    rig.right(0);
    rig.item("Remove", false);
    rig.keys("escape");
    rig.expect(&two_cards(), true, &[]);

    let position = rig.card(1);
    rig.replace(1, "before-paint");
    let kernel = &rig.world.kernel;
    rig.view.update(|window, cx| {
        rig.bridge.furnish(kernel, &kernel.plugins(), &mut Vec::new(), &mut Vec::new(), cx);
        window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent {
            position, button: MouseButton::Right, modifiers: Modifiers::default(), click_count: 1, first_mouse: false,
        }), cx);
    });
    rig.view.simulate_mouse_up(position, MouseButton::Right, Modifiers::default());
    rig.item("Remove", false);
    rig.keys("escape");
    rig.expect(&two_cards(), true, &[]);
    rig.right(1);
    rig.pick("Remove");
    let mut next = two_cards();
    next.remove("2").unwrap();
    rig.expect(&next, true, &[BoardDeed::Changed(next.clone())]);
    rig.close();
}

#[gpui::test]
fn same_named_neighbors_and_settings_refresh_do_not_cancel_the_original(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let mut expected = two_cards();
    for index in 0..PAIR.len() {
        rig.right(index);
        rig.replace(1 - index, "neighbor");
        let item = &mut expected.items[index];
        item.revision += 1;
        item.settings.insert("city".into(), Setting::Text("Oslo".into()));
        let id = item.id.clone().into();
        rig.view.update(|_, cx| rig.board.update(cx, |board, cx| board.set_layout(expected.clone(), cx)));
        rig.refresh();
        rig.pick("Widget settings");
        rig.expect(&expected, true, &[BoardDeed::Settings { id }]);
    }
    rig.right(0);
    rig.replace(1, "other");
    rig.refresh();
    rig.pick("Remove");
    expected.remove("1").unwrap();
    rig.expect(&expected, true, &[BoardDeed::Changed(expected.clone())]);
    rig.close();
}

#[gpui::test]
fn changing_the_owner_disables_only_card_actions_and_keeps_menu_focus(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    rig.keys("shift-f10");
    rig.item("Widget settings", true);
    let focus = rig.view.update(|window, cx| window.focused(cx).unwrap());
    rig.replace(0, "new");
    rig.refresh();
    rig.item("Widget settings", false);
    rig.item("Remove", false);
    rig.item("Add widget", true);
    rig.item("Done", true);
    rig.view.update(|window, _| assert!(focus.is_focused(window)));
    rig.keys("a right enter");
    rig.expect(&two_cards(), true, &[]);
    rig.keys("shift-f10");
    rig.keys("a right enter");
    let mut expected = two_cards();
    expected.add(FIRST, CLOCK, WidgetSize::S).unwrap();
    rig.expect(&expected, true, &[BoardDeed::Changed(expected.clone())]);
    rig.right(1);
    rig.replace(1, "new");
    rig.refresh();
    rig.item("Remove", false);
    rig.pick("Done");
    rig.expect(&expected, false, &[BoardDeed::Editing(false)]);
    rig.close();
}

#[gpui::test]
fn only_a_still_missing_or_still_disabled_card_can_be_removed(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let kernel = rig.world.kernel.clone();
    rig.runtime.block_on(kernel.turn_off(FIRST, Why::User)).unwrap();
    rig.runtime.block_on(kernel.uninstall(SECOND, true)).unwrap();
    rig.refresh();
    rig.right(0);
    let remove = rig.item("Remove", true);
    rig.runtime.block_on(kernel.turn_on(FIRST)).unwrap();
    rig.runtime.block_on(rig.world.up(FIRST));
    rig.click(remove);
    rig.expect(&two_cards(), true, &[]);
    rig.right(1);
    let remove = rig.item("Remove", true);
    rig.replace(1, "reinstalled");
    rig.click(remove);
    rig.expect(&two_cards(), true, &[]);

    rig.runtime.block_on(kernel.turn_off(FIRST, Why::User)).unwrap();
    rig.runtime.block_on(kernel.uninstall(SECOND, true)).unwrap();
    rig.refresh();
    let mut expected = two_cards();
    for (index, id) in [(1, "2"), (0, "1")] {
        rig.right(index);
        rig.pick("Remove");
        expected.remove(id).unwrap();
        rig.expect(&expected, true, &[BoardDeed::Changed(expected.clone())]);
    }
    rig.close();
}

#[gpui::test]
fn a_detached_board_cannot_act_or_keep_the_host_alive(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let bridge = Rc::downgrade(&rig.bridge);
    let kernel = Arc::downgrade(&rig.world.kernel);
    rig.right(0);
    let remove = rig.item("Remove", true);
    rig.bridge.home.take();
    rig.click(remove);
    rig.expect(&two_cards(), true, &[]);
    rig.close();
    assert!(bridge.upgrade().is_none());
    assert!(kernel.upgrade().is_none());
}
