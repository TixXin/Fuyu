use std::{cell::{Cell, RefCell}, time::Duration};

use app_kernel::{PluginRecord, PluginState};
use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_native::{Desk, Pixels, Point, Row, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::PluginRuntime;
use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};

use super::*;
use host::Call::{Remove, Through};

fn shown() -> Saved {
    let mut saved = pair();
    saved.settings.on = true;
    saved
}

fn command(rows: &[Row], name: &str) -> Option<String> {
    rows.iter().find_map(|row| match row {
        Row::Command { id, label, enabled: true, .. } if label.starts_with(name) => Some(id.clone()),
        Row::More { rows, .. } => command(rows, name),
        _ => None,
    })
}

fn clock(standing: Standing) -> WidgetKind {
    WidgetKind {
        plugin: PLUGIN.into(),
        widget: "clock".into(),
        title: "Clock".into(),
        maker: Default::default(),
        icon: IconSource::Name("clock".into()),
        sizes: Vec::new(),
        standing,
        settings: true,
    }
}

struct Menu {
    host: Host,
    rows: Rc<RefCell<Vec<Row>>>,
    cursor: Rc<Cell<Point>>,
}

impl Menu {
    fn new(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let host = Host::new(kind, cx);
        host.external_edit(&pair(), &shown());
        let rows = Rc::new(RefCell::new(Vec::new()));
        let cursor = Rc::new(Cell::new(Point { x: 336, y: 96 }));
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let (received, position) = (rows.clone(), cursor.clone());
        let eyes = Eyes {
            desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
            menu: Rc::new(move |items, _, _| *received.borrow_mut() = items),
            cursor: Rc::new(move || Some(position.get())),
            points: false,
        };
        cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            host.attach_with(eyes, shown(), cx);
            host.bridge.furnish_desktop(&[clock(Standing::Starting)], cx);
        });
        cx.run_until_parked();
        Self { host, rows, cursor }
    }

    fn ask(&self, id: &str, cx: &mut TestAppContext) -> Vec<Row> {
        let window = cx.read(|cx| self.host.bridge.desktop_window(id, cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        self.rows.take()
    }

    fn row(&self, id: &str, name: &str, cx: &mut TestAppContext) -> String {
        command(&self.ask(id, cx), name).expect("menu row")
    }

    fn pick(&self, row: &str, cx: &mut App) {
        assert!(self.host.bridge.desktop_picked(row, cx));
    }

    fn enable_in_queue(&self, cx: &mut App) {
        let before = self.host.visible(cx);
        let approval = super::super::menu::Approval::simulated_enable(&self.host.bridge, before.cards.get("1").unwrap());
        let mut after = before.clone();
        assert!(after.cards.set_click_through("1", true));
        {
            let mut desks = self.host.bridge.desktop.borrow_mut();
            let desk = desks.as_mut().unwrap();
            let Write::Source(source) = &desk.write else { panic!() };
            assert!(desk.state.select(&before, &after, approval, source.as_ref()));
        }
        self.host.layout(cx, |saved| *saved = after);
    }

    fn check_owner(&self, expected: &PluginState) {
        let states = self.host.selections();
        assert_eq!(states.len(), 1);
        let PluginRecord::Installed(first) = &states[0][PLUGIN] else { panic!() };
        assert_eq!(first.same_package(expected), Some(true));
        assert_eq!(first.runtime, expected.runtime);
        assert_eq!(first.since, expected.since);
        assert_eq!(first.saved_on(), expected.saved_on());
    }
}

#[gpui::test]
fn the_opening_installation_survives_disable_and_a_drag_of_the_other_copy(cx: &mut TestAppContext) {
    for (kind, disabled) in [(Rust, false), (Rust, true), (Node, false), (Node, true)] {
        let menu = Menu::new(kind, cx);
        cx.update(|cx| menu.host.bridge.furnish_desktop(&[clock(Standing::Ready)], cx));
        cx.run_until_parked();
        let first = menu.host.owner();
        let row = menu.row("1", "点穿", cx);
        let window = cx.read(|cx| menu.host.bridge.desktop_window("2", cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        let at = point(px(80.0), px(80.0));
        pane.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        menu.cursor.set(Point { x: 464, y: 160 });
        pane.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        if disabled {
            menu.host.disable();
        }
        assert_eq!(menu.host.owner().saved_on(), !disabled);
        cx.update(|cx| {
            menu.pick(&row, cx);
            menu.pick(&row, cx);
            assert_eq!(menu.host.confirmed(), shown());
        });
        let mut expected = shown();
        assert!(expected.cards.set_click_through("1", false));
        menu.host.check(cx, &[(Through(1, false), Ok(Written))], 1, &expected);
        menu.check_owner(&first);
        pane.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        if disabled {
            menu.host.check(cx, &[], 0, &expected);
        } else {
            let other = &mut expected.cards.items[1];
            other.frame = other.frame.at(384.0, 80.0);
            other.home = Home { id: "main".into(), key: "0,0:1920x1080".into() };
            menu.host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        }
        menu.host.close();
    }
}

#[gpui::test]
fn returning_to_the_original_value_still_writes_the_eight_admitted_switches_in_order(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let send = cx.update(|cx| menu.host.hold(cx, |s| city(s, 1, 1, "Oslo")));
        let mut calls = vec![(Card(2, 1), Ok(Written))];
        for _ in 0..4 {
            let row = menu.row("1", "点穿", cx);
            cx.update(|cx| {
                menu.pick(&row, cx);
                menu.enable_in_queue(cx);
            });
            calls.extend([(Through(1, false), Ok(Written)), (Through(1, true), Ok(Written))]);
        }
        let overflow = menu.row("1", "移除", cx);
        cx.update(|cx| {
            menu.pick(&overflow, cx);
            assert!(menu.host.visible(cx).cards.get("1").unwrap().click_through);
            send(cx);
        });
        let mut expected = shown();
        city(&mut expected, 1, 1, "Oslo");
        menu.host.check(cx, &calls, 9, &expected);
        assert_eq!(menu.host.confirmed(), expected);
        menu.host.close();
    }
}

#[gpui::test]
fn pending_positions_and_two_copies_keep_their_own_writes(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let row = menu.row("1", "点穿", cx);
        let mut expected = shown();
        expected.cards.items[0].frame.top = 192.0;
        menu.host.external_edit(&shown(), &expected);
        cx.update(|cx| {
            menu.host.layout(cx, |saved| saved.cards.items[1].frame.left = 320.0);
            menu.host.patch(2, 0, "Paris", cx);
            menu.pick(&row, cx);
            menu.host.layout(cx, |saved| saved.cards.items[1].frame.left = 448.0);
        });
        expected.cards.items[1].frame.left = 448.0;
        city(&mut expected, 1, 1, "Paris");
        assert!(expected.cards.set_click_through("1", false));
        menu.host.check(cx, &[
            (Layout, Ok(Written)), (Card(2, 1), Ok(Written)),
            (Layout, Ok(Written)), (Through(1, false), Ok(Written)),
        ], 4, &expected);
        assert_eq!(menu.host.confirmed(), expected);
        menu.host.close();
    }
}

#[gpui::test]
fn removal_waits_for_its_exact_revision_and_never_follows_a_concurrent_move(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for moved in [false, true] {
            let menu = Menu::new(kind, cx);
            let send = cx.update(|cx| menu.host.hold(cx, |s| city(s, 0, 1, "Paris")));
            let row = menu.row("1", "移除", cx);
            let mut expected = shown();
            if moved {
                expected.cards.items[0].frame.left = 48.0;
                menu.host.external_edit(&shown(), &expected);
            }
            cx.update(|cx| {
                menu.pick(&row, cx);
                assert!(menu.host.visible(cx).cards.get("1").is_none());
                menu.host.patch(2, 0, "Tokyo", cx);
                send(cx);
            });
            let mut calls = vec![(Card(1, 1), Ok(Written))];
            city(&mut expected, 0, 1, "Paris");
            city(&mut expected, 1, 1, "Tokyo");
            if !moved {
                calls.push((Remove(1), Ok(Written)));
                expected.cards.remove("1").unwrap();
            }
            calls.push((Card(2, 1), Ok(Written)));
            menu.host.check(cx, &calls, calls.len(), &expected);
            assert_eq!(menu.host.confirmed(), expected);
            menu.host.close();
        }
    }
}

#[gpui::test]
fn the_last_drop_precedes_removal_even_when_the_first_confirmation_is_unreadable(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for fail_read in [false, true] {
            let menu = Menu::new(kind, cx);
            let send = cx.update(|cx| menu.host.hold(cx, |s| s.cards.items[0].frame.left = 48.0));
            cx.update(|cx| menu.host.layout(cx, |s| s.cards.items[0].frame.top = 192.0));
            let row = menu.row("1", "移除", cx);
            if fail_read {
                menu.host.fail_read();
            }
            cx.update(|cx| {
                menu.pick(&row, cx);
                send(cx);
            });
            let mut expected = shown();
            expected.cards.remove("1").unwrap();
            menu.host.check(cx, &[
                (Layout, Ok(Written)), (Layout, Ok(Written)), (Remove(1), Ok(Written)),
            ], 3, &expected);
            menu.host.close();
        }
    }
}

#[gpui::test]
fn a_failed_revision_drops_only_its_dependent_removal(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let send = cx.update(|cx| menu.host.hold(cx, |s| city(s, 0, 1, "Paris")));
        let row = menu.row("1", "移除", cx);
        menu.host.fail_next();
        cx.update(|cx| {
            menu.pick(&row, cx);
            menu.host.patch(2, 0, "Tokyo", cx);
            send(cx);
        });
        let mut expected = shown();
        city(&mut expected, 1, 1, "Tokyo");
        menu.host.check(cx, &[(Card(1, 1), Err("disk full".into())), (Card(2, 1), Ok(Written))], 1, &expected);
        assert!(menu.host.selections().is_empty());
        menu.host.close();
    }
}

#[gpui::test]
fn menu_preview_stale_rows_and_ordinary_actions_cannot_claim_a_card_write(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let stale = menu.row("1", "点穿", cx);
        let expired = menu.row("2", "移除", cx);
        cx.executor().advance_clock(Duration::from_secs(121));
        cx.update(|cx| {
            menu.pick(&stale, cx);
            menu.pick(&expired, cx);
            assert!(!menu.host.bridge.desktop_picked("other", cx));
        });
        menu.host.check(cx, &[], 0, &shown());
        let resize = menu.row("2", "宽", cx);
        cx.update(|cx| menu.pick(&resize, cx));
        let mut expected = shown();
        expected.cards.items[1].frame = Frame::new(256.0, 16.0, 480.0, 160.0);
        expected.cards.items[1].home = Home { id: "main".into(), key: "0,0:1920x1080".into() };
        menu.host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        let lock = menu.row("1", "锁定位置", cx);
        cx.update(|cx| menu.pick(&lock, cx));
        expected.settings.locked = true;
        menu.host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        let _preview = menu.row("1", "移除", cx);
        cx.update(|cx| menu.host.layout(cx, |s| { s.cards.set_click_through("1", false); }));
        expected.cards.items[0].click_through = false;
        menu.host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        let add = menu.row("2", "Clock", cx);
        cx.update(|cx| menu.pick(&add, cx));
        cx.run_until_parked();
        let added = cx.read(|cx| menu.host.visible(cx));
        assert_eq!(&added.cards.items[..2], &expected.cards.items);
        assert_eq!(added.cards.items.len(), 3);
        assert!(added.cards.get("3").unwrap().frame.is_good());
        menu.host.check(cx, &[(Layout, Ok(Written))], 1, &added);
        assert!(menu.host.selections().is_empty());
        menu.host.close();
    }
}

#[gpui::test]
fn reinstall_after_selection_cannot_be_authorized_by_a_new_menu_or_layout(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for (label, call) in [("移除", Remove(1)), ("点穿", Through(1, false))] {
            let menu = Menu::new(kind, cx);
            let first = menu.host.owner();
            let release = cx.update(|cx| menu.host.hold(cx, |s| s.cards.items[1].frame.left = 320.0));
            let row = menu.row("1", label, cx);
            cx.update(|cx| {
                menu.pick(&row, cx);
                menu.host.install("same-version");
                menu.host.layout(cx, |s| s.cards.items.last_mut().unwrap().frame.left = 448.0);
            });
            assert_eq!(menu.host.owner().same_package(&first), Some(false));
            let fresh = menu.row("2", "移除", cx);
            cx.update(|cx| {
                menu.pick(&row, cx);
                release(cx);
            });
            let mut expected = shown();
            expected.cards.items[1].frame.left = 448.0;
            menu.host.check(cx, &[
                (Layout, Ok(Written)), (call, Ok(Conflict)), (Layout, Ok(Written)),
            ], 2, &expected);
            menu.check_owner(&first);
            cx.update(|cx| menu.pick(&fresh, cx));
            expected.cards.remove("2").unwrap();
            menu.host.check(cx, &[(Remove(2), Ok(Written))], 1, &expected);
            menu.check_owner(&menu.host.owner());
            menu.host.close();
        }
    }
}

#[gpui::test]
fn an_observed_removal_then_identical_recreation_cancels_the_queued_choice(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for (label, before_pick) in [("移除", false), ("点穿", false), ("移除", true), ("点穿", true)] {
            let menu = Menu::new(kind, cx);
            let row = menu.row("1", label, cx);
            let mut missing = shown();
            missing.cards.remove("1").unwrap();
            cx.update(|cx| {
                menu.host.patch(2, 0, "Paris", cx);
                if !before_pick {
                    menu.pick(&row, cx);
                }
                menu.host.external_edit(&shown(), &missing);
                menu.host.bridge.set_desktop(missing.clone(), cx);
                menu.host.external(&shown());
                menu.host.bridge.set_desktop(shown(), cx);
                if before_pick {
                    menu.pick(&row, cx);
                }
            });
            let mut expected = shown();
            city(&mut expected, 1, 1, "Paris");
            menu.host.check(cx, &[(Card(2, 1), Ok(Written))], 1, &expected);
            assert!(menu.host.selections().is_empty());
            menu.host.close();
        }
    }
}

#[gpui::test]
fn a_missing_or_withdrawn_provider_allows_only_recovery_on_the_original_copy(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for missing in [false, true] {
            let menu = Menu::new(kind, cx);
            if missing {
                menu.host.uninstall();
            } else {
                menu.host.install_widget("withdrawn", "timer");
            }
            cx.update(|cx| menu.host.bridge.furnish_desktop(&[], cx));
            let rows = menu.ask("1", cx);
            assert!(command(&rows, "锁定位置").is_none());
            let off = command(&rows, "点穿").unwrap();
            cx.update(|cx| menu.pick(&off, cx));
            let mut expected = shown();
            assert!(expected.cards.set_click_through("1", false));
            menu.host.check(cx, &[(Through(1, false), Ok(Written))], 1, &expected);
            let rows = menu.ask("1", cx);
            assert!(command(&rows, "点穿").is_none());
            let remove = command(&rows, "移除").unwrap();
            cx.update(|cx| {
                menu.pick(&remove, cx);
                menu.pick(&remove, cx);
            });
            expected.cards.remove("1").unwrap();
            menu.host.check(cx, &[(Remove(1), Ok(Written))], 1, &expected);
            let states = menu.host.selections();
            assert_eq!(states.len(), 2);
            for state in states {
                if missing {
                    assert!(!state.contains_key(PLUGIN));
                } else {
                    let PluginRecord::Installed(first) = &state[PLUGIN] else { panic!() };
                    assert_eq!(first.same_package(&menu.host.owner()), Some(true));
                    assert_eq!(first.declares_widget("clock"), Some(false));
                }
            }
            menu.host.close();
        }
    }
}

#[gpui::test]
fn an_identical_concurrent_switch_is_confirmed_without_another_change(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let row = menu.row("1", "点穿", cx);
        let mut expected = shown();
        expected.cards.items[0].click_through = false;
        cx.update(|cx| {
            menu.pick(&row, cx);
            menu.host.external_edit(&shown(), &expected);
        });
        menu.host.check(cx, &[(Through(1, false), Ok(Unchanged))], 0, &expected);
        assert_eq!(menu.host.confirmed(), expected);
        menu.host.close();
    }
}

#[gpui::test]
fn an_install_after_missing_package_recovery_was_chosen_blocks_the_save(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        menu.host.uninstall();
        cx.update(|cx| menu.host.bridge.furnish_desktop(&[], cx));
        let row = menu.row("1", "移除", cx);
        cx.update(|cx| {
            menu.pick(&row, cx);
            menu.host.install("replacement");
        });
        menu.host.check(cx, &[(Remove(1), Ok(Conflict))], 0, &shown());
        let selections = menu.host.selections();
        assert_eq!(selections.len(), 1);
        assert!(!selections[0].contains_key(PLUGIN));
        menu.host.close();
    }
}

#[gpui::test]
fn a_busy_gate_and_a_failed_read_never_fall_back_to_layout(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let remove = menu.row("1", "移除", cx);
        cx.update(|cx| menu.pick(&remove, cx));
        menu.host.busy(|| cx.run_until_parked());
        menu.host.check(cx, &[(Remove(1), Ok(Conflict))], 0, &shown());

        let off = menu.row("1", "点穿", cx);
        menu.host.fail_raw();
        cx.update(|cx| menu.pick(&off, cx));
        menu.host.check(cx, &[], 0, &shown());
        let off = menu.row("1", "点穿", cx);
        menu.host.fail_next();
        menu.host.fail_read();
        cx.update(|cx| {
            menu.pick(&off, cx);
            menu.host.patch(2, 0, "Tokyo", cx);
            menu.host.layout(cx, |s| s.cards.items[1].frame.top = 160.0);
        });
        let mut expected = shown();
        city(&mut expected, 1, 1, "Tokyo");
        expected.cards.items[1].frame.top = 160.0;
        menu.host.check(cx, &[
            (Through(1, false), Err("disk full".into())), (Layout, Ok(Written)), (Card(2, 1), Ok(Written)),
        ], 2, &expected);
        cx.update(|cx| {
            menu.pick(&off, cx);
            menu.host.bridge.set_desktop(expected.clone(), cx);
        });
        menu.host.check(cx, &[], 0, &expected);
        menu.host.close();
    }
}

#[gpui::test]
fn a_success_without_readback_keeps_the_confirmation_until_a_fresh_notification(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let remove = menu.row("1", "移除", cx);
        menu.host.fail_read();
        cx.update(|cx| menu.pick(&remove, cx));
        cx.run_until_parked();
        let mut expected = shown();
        expected.cards.remove("1").unwrap();
        menu.host.stored(&[(Remove(1), Ok(Written))], 1, &expected);
        assert_eq!(menu.host.confirmed(), shown());
        assert_eq!(cx.read(|cx| menu.host.visible(cx)), shown());
        let stale = menu.row("1", "点穿", cx);
        cx.update(|cx| {
            menu.host.bridge.set_desktop(expected.clone(), cx);
            menu.pick(&stale, cx);
            menu.pick(&remove, cx);
        });
        menu.host.check(cx, &[], 0, &expected);
        menu.host.close();
    }
}

#[gpui::test]
fn a_reused_number_with_a_different_widget_is_read_back_without_a_write(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let row = menu.row("1", "移除", cx);
        let mut replacement = shown();
        replacement.cards.items[0].widget = "calendar".into();
        menu.host.external(&replacement);
        cx.update(|cx| menu.pick(&row, cx));
        menu.host.check(cx, &[], 0, &replacement);
        assert_eq!(menu.host.confirmed(), replacement);
        menu.host.close();
    }
}

#[gpui::test]
fn a_late_receipt_cannot_settle_a_new_selection_on_the_same_desktop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let off = menu.row("1", "点穿", cx);
        let old = cx.update(|cx| {
            menu.pick(&off, cx);
            let pending = menu.host.bridge.desktop.borrow().as_ref().unwrap().state.cards.front().unwrap();
            Job { original: shown(), edit: Edit::Card(pending) }
        });
        let mut expected = shown();
        expected.cards.items[0].click_through = false;
        menu.host.check(cx, &[(Through(1, false), Ok(Written))], 1, &expected);
        let remove = menu.row("2", "移除", cx);
        cx.update(|cx| {
            menu.pick(&remove, cx);
            let desktop = menu.host.bridge.desktop().unwrap();
            menu.host.bridge.desktop_saved(&desktop, &old, Ok(Conflict), cx);
            assert!(menu.host.visible(cx).cards.get("2").is_none());
        });
        expected.cards.remove("2").unwrap();
        menu.host.check(cx, &[(Remove(2), Ok(Written))], 1, &expected);
        menu.host.close();
    }
}

#[gpui::test]
fn replacement_desktops_never_receive_the_old_commit_or_its_receipt(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::new(kind, cx);
        let row = menu.row("1", "移除", cx);
        cx.update(|cx| {
            let old = menu.host.bridge.desktop().unwrap();
            menu.pick(&row, cx);
            let pending = menu.host.bridge.desktop.borrow().as_ref().unwrap().state.cards.front().unwrap();
            let job = Job { original: shown(), edit: Edit::Card(pending) };
            menu.host.attach(shown(), cx);
            menu.host.bridge.desktop_saved(&old, &job, Ok(Written), cx);
            menu.pick(&row, cx);
        });
        menu.host.check(cx, &[], 0, &shown());
        menu.host.close();
    }
}
