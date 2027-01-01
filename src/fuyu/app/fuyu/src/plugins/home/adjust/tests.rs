use std::{rc::Rc, sync::Arc, time::Duration};

use app_kernel::{News, Preferences};
use app_kit::{Motion, Spec, Theme};
use app_shell_core::board::{HOLD_MS, layout::Layout, size::WidgetSize};
use app_shell_settings::{Desk, FreshSettings, OpenFresh};
use app_shell_ui::{HeaderEntry, Host, Room, board::welcome::{Inventory, Welcome}};
use gpui::{
    AppContext, Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, Point, Role,
    TestAppContext, VisualTestContext, point, px, size,
};

use super::{Bridge, HOME, Island, press};
use crate::plugins::{bridge::Msg, home::{ADJUST, Kept}};

struct Rig {
    bridge: Rc<Bridge>,
    island: Entity<Island>,
    view: VisualTestContext,
    folder: tempfile::TempDir,
}

impl Rig {
    fn new(cx: &mut TestAppContext) -> Self {
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let (bridge, _) = Bridge::new(true);
        let host = bridge.clone();
        let owner = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let island = owner.update(cx, |_, _, cx| cx.entity()).unwrap();
        let mut view = VisualTestContext::from_window(owner.into(), cx);
        view.simulate_resize(size(px(1000.0), px(700.0)));
        view.simulate_accessibility_activation();
        let mut rig = Self { bridge, island, view, folder: tempfile::tempdir().unwrap() };
        rig.rebuild();
        rig
    }

    fn rebuild(&mut self) {
        let store = Preferences::open(self.folder.path().join("home.json")).0;
        let mut layout = Layout::default();
        layout.add("one", "meter", WidgetSize::S).unwrap();
        let bridge = &self.bridge;
        self.view.update(|window, cx| self.island.update(cx, |island, cx| {
            bridge.begin_home(|_| {}, island, window, cx);
            bridge.kept(Kept { glance: None, layout: Some(layout), old: None, done: Default::default(), store }, island, window, cx);
            bridge.board().unwrap().update(cx, |board, cx| {
                board.inventory(Inventory::Active, true, cx);
                board.welcome(Welcome::Idle, cx);
                board.set_kinds(Vec::new(), cx);
            });
            island.set_headers(vec![HeaderEntry { key: ADJUST.into(), plugin: Default::default(), pages: vec![HOME.into()] }], cx);
            bridge.open_home(island, window, cx);
            bridge.home_seen(true, cx);
        }));
        self.advance(Duration::from_secs(1));
    }

    fn advance(&mut self, time: Duration) {
        self.view.run_until_parked();
        self.view.executor().advance_clock(time);
        self.view.update(|window, _| window.refresh());
        self.view.run_until_parked();
    }

    fn middle(&mut self, role: Role, label: Option<&str>) -> Point<Pixels> {
        self.view.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let (_, node) = tree.nodes.iter().find(|(_, node)| {
                node.role() == role && label.is_none_or(|name| node.label() == Some(name))
            }).unwrap();
            let rect = node.bounds().unwrap();
            let scale = 2.0 * f64::from(window.scale_factor());
            point(px(((rect.x0 + rect.x1) / scale) as f32), px(((rect.y0 + rect.y1) / scale) as f32))
        })
    }

    fn changes(&mut self) -> Entity<Vec<bool>> {
        let board = self.bridge.board().unwrap();
        self.view.update(|_, cx| cx.new(|cx| {
            cx.observe(&board, |states: &mut Vec<bool>, board, cx| {
                let editing = board.read(cx).is_editing();
                if states.last() != Some(&editing) {
                    states.push(editing);
                }
            }).detach();
            vec![board.read(cx).is_editing()]
        }))
    }

    fn expect(&mut self, states: &Entity<Vec<bool>>, expected: &[bool]) {
        self.view.run_until_parked();
        self.view.update(|_, cx| {
            assert_eq!(states.read(cx).as_slice(), expected);
            assert_eq!(self.bridge.board().unwrap().read(cx).is_editing(), *expected.last().unwrap());
            assert!(!self.bridge.home_save_pending());
        });
    }
}

#[gpui::test]
fn two_header_clicks_enter_and_finish_once_each(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let at = rig.middle(Role::Button, Some("调整布局"));
    rig.view.simulate_click(at, Modifiers::default());
    rig.expect(&states, &[false, true]);
    rig.advance(Motion::STANDARD.press_gap + Duration::from_millis(1));
    rig.view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    rig.expect(&states, &[false, true]);
    rig.view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    rig.expect(&states, &[false, true, false]);
}

#[gpui::test]
fn the_header_finishes_an_edit_started_by_holding_a_widget(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let adjust = rig.middle(Role::Button, Some("调整布局"));
    let widget = rig.middle(Role::ListItem, None);
    rig.view.simulate_mouse_down(widget, MouseButton::Left, Modifiers::default());
    rig.advance(Duration::from_secs_f64(HOLD_MS / 1000.0) + Duration::from_millis(1));
    rig.view.simulate_mouse_up(widget, MouseButton::Left, Modifiers::default());
    rig.expect(&states, &[false, true]);
    rig.view.simulate_click(adjust, Modifiers::default());
    rig.expect(&states, &[false, true, false]);
}

#[gpui::test]
fn escape_allows_the_same_action_to_start_again_and_background_folds_wait(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let adjust = press(&rig.bridge);
    rig.view.update(&adjust);
    rig.expect(&states, &[false, true]);
    rig.view.update(|window, cx| rig.island.update(cx, |island, cx| {
        rig.bridge.take(Msg::Editing(false), island, window, cx);
        let fold = News::FoldRequested { plugin: None, by_user: false };
        rig.bridge.take(Msg::News(fold), island, window, cx);
        assert!(island.is_open());
        assert_eq!(island.active_page().map(|key| key.as_ref()), Some(HOME));
    }));
    rig.expect(&states, &[false, true]);
    rig.view.update(|_, cx| assert!(rig.bridge.escape(&HOME.into(), cx)));
    rig.expect(&states, &[false, true, false]);
    rig.view.update(adjust);
    rig.expect(&states, &[false, true, false, true]);
}

#[gpui::test]
fn a_keyboard_press_can_finish_the_current_edit(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    rig.view.update(press(&rig.bridge));
    rig.expect(&states, &[false, true]);
    for key in ["tab", "tab", "enter"] {
        rig.view.simulate_keystrokes(key);
        rig.view.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
        rig.view.run_until_parked();
    }
    rig.expect(&states, &[false, true, false]);
}

#[gpui::test]
fn an_old_action_cannot_edit_either_board_or_keep_the_previous_one_alive(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let stale = press(&rig.bridge);
    let old = rig.bridge.board().unwrap();
    let weak = old.downgrade();
    rig.rebuild();
    let states = rig.changes();
    rig.view.update(&stale);
    rig.expect(&states, &[false]);
    rig.view.update(|_, cx| assert!(!old.read(cx).is_editing()));
    drop(old);
    rig.advance(Duration::from_secs(1));
    assert!(weak.upgrade().is_none());
    rig.view.update(&stale);
    rig.expect(&states, &[false]);
    rig.view.update(press(&rig.bridge));
    rig.expect(&states, &[false, true]);
    rig.view.update(stale);
    rig.expect(&states, &[false, true]);
}

#[gpui::test]
fn missing_hidden_and_unrendered_boards_ignore_the_header(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let adjust = press(&rig.bridge);
    rig.view.update(|window, cx| {
        let home = rig.bridge.home.take();
        adjust(window, cx);
        let missing = press(&rig.bridge);
        *rig.bridge.home.borrow_mut() = home;
        missing(window, cx);
    });
    rig.expect(&states, &[false]);
    rig.view.update(|window, cx| {
        rig.bridge.home_seen(false, cx);
        adjust(window, cx);
    });
    rig.expect(&states, &[false]);
    rig.view.update(|_, cx| {
        rig.bridge.home_seen(true, cx);
        rig.bridge.welcome(Welcome::Starting, cx);
    });
    rig.advance(Duration::from_secs(1));
    rig.view.update(adjust);
    rig.expect(&states, &[false]);
}

#[gpui::test]
fn leaving_home_blocks_the_action_even_before_the_visibility_message(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let adjust = press(&rig.bridge);
    rig.view.update(|window, cx| {
        rig.island.update(cx, |island, cx| {
            let mut other = rig.bridge.home_entry();
            other.key = "two#page".into();
            island.set_pages(vec![rig.bridge.home_entry(), other], cx);
            island.go("two#page", window, cx);
        });
        adjust(window, cx);
    });
    rig.expect(&states, &[false]);
}

#[gpui::test]
fn the_settings_preview_cannot_start_or_finish_a_real_edit(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx);
    let states = rig.changes();
    let kept = Preferences::open(rig.folder.path().join("settings.json")).0;
    let opened = OpenFresh { source: Arc::new(Desk::new(kept.clone())), kept, island: Some(rig.island.clone()) };
    let preview = cx.add_window(move |window, cx| FreshSettings::new_offscreen(opened, window, cx));
    let adjust = press(&rig.bridge);
    preview.update(cx, |_, window, cx| adjust(window, cx)).unwrap();
    rig.expect(&states, &[false]);
    rig.view.update(&adjust);
    rig.expect(&states, &[false, true]);
    preview.update(cx, |_, window, cx| adjust(window, cx)).unwrap();
    rig.expect(&states, &[false, true]);
}
