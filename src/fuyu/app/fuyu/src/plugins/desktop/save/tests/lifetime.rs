use std::cell::RefCell;

use app_kit::{Spec, Theme, icon::IconSource};
use app_shell_native::{Desk, Pixels, Row, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::PluginRuntime;
use gpui::{Modifiers, MouseButton, VisualTestContext, point, px};

use super::*;
use host::Call::{Remove, Through};

fn original() -> Saved {
    let mut saved = pair();
    saved.settings.on = true;
    saved.cards.made = 42;
    saved.cards.items[0].id = "41".into();
    saved.cards.items[1].id = "42".into();
    saved
}

fn notify(host: &Host, current: &Saved, replaced: bool, cx: &mut App) {
    if replaced {
        let mut missing = current.clone();
        missing.cards.remove("41").unwrap();
        host.bridge.set_desktop(missing, cx);
    }
    host.bridge.set_desktop(current.clone(), cx);
}

fn receipt(host: &Host, job: &Job, result: Result<DesktopSave, String>, cx: &mut App) {
    let desktop = host.bridge.desktop().unwrap();
    host.bridge.desktop_saved(&desktop, job, result, cx);
}

struct Menu {
    host: Host,
    rows: Rc<RefCell<Vec<Row>>>,
}

impl Menu {
    fn open(kind: PluginRuntime, cx: &mut TestAppContext) -> Self {
        let host = Host::new(kind, cx);
        host.external(&original());
        let rows = Rc::new(RefCell::new(Vec::new()));
        let received = rows.clone();
        let area = Pixels::new(0, 0, 1920, 1080);
        let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
        let eyes = Eyes {
            desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
            menu: Rc::new(move |items, _, _| *received.borrow_mut() = items),
            points: false,
            cursor: Rc::new(|| None),
        };
        cx.update(|cx| {
            app_kit::install(Theme::new(&Spec::default()), cx);
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            host.attach_with(eyes, original(), cx);
            host.bridge.furnish_desktop(&[WidgetKind {
                plugin: PLUGIN.into(),
                widget: "clock".into(),
                title: "Clock".into(),
                maker: Default::default(),
                icon: IconSource::Name("clock".into()),
                sizes: Vec::new(),
                standing: Standing::Starting,
                settings: true,
            }], cx);
        });
        cx.run_until_parked();
        Self { host, rows }
    }

    fn row(&self, label: &str, cx: &mut TestAppContext) -> String {
        let window = cx.read(|cx| self.host.bridge.desktop_window("41", cx)).unwrap();
        let mut pane = VisualTestContext::from_window(window, cx);
        pane.run_until_parked();
        pane.simulate_mouse_down(point(px(80.0), px(80.0)), MouseButton::Right, Modifiers::default());
        self.rows.take().into_iter().find_map(|row| match row {
            Row::Command { id, label: name, enabled: true, .. } if name.starts_with(label) => Some(id),
            _ => None,
        }).expect("desktop card action")
    }
}

#[gpui::test]
fn a_menu_write_waiting_inside_source_cannot_change_a_recreated_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for remove in [false, true] {
            for replaced in [false, true] {
                let menu = Menu::open(kind, cx);
                let host = &menu.host;
                let row = menu.row(if remove { "移除" } else { "点穿" }, cx);
                let mut job = cx.update(|cx| host.hold_card(cx, |cx| assert!(host.bridge.desktop_picked(&row, cx))));
                let mut proposed = original();
                let call = if remove {
                    proposed.cards.remove("41").unwrap();
                    Remove(41)
                } else {
                    assert!(proposed.cards.set_click_through("41", false));
                    Through(41, false)
                };
                assert_eq!(job.original, original());
                assert_eq!(cx.read(|cx| host.visible(cx)), proposed);
                let mut current = original();
                current.cards.items[1].frame.left = 448.0;
                host.external_edit(&original(), &current);
                let result = host.write_waiting(&mut job, &current, &proposed, || {
                    cx.update(|cx| notify(host, &current, replaced, cx));
                });
                let expected = if replaced { Conflict } else { Written };
                assert_eq!(result, Ok(expected));
                cx.update(|cx| receipt(host, &job, result, cx));
                let mut latest = if replaced { current } else { proposed };
                latest.cards.items.last_mut().unwrap().frame.left = 448.0;
                host.check(cx, &[(call, Ok(expected))], usize::from(!replaced), &latest);
                if replaced {
                    let fresh = menu.row("点穿", cx);
                    cx.update(|cx| assert!(host.bridge.desktop_picked(&fresh, cx)));
                    assert!(latest.cards.set_click_through("41", false));
                    host.check(cx, &[(Through(41, false), Ok(Written))], 1, &latest);
                }
                menu.host.close();
            }
        }
    }
}

#[gpui::test]
fn a_sibling_write_rebases_only_the_live_configuration_chain_and_removal(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replaced in [false, true] {
            let menu = Menu::open(kind, cx);
            let host = &menu.host;
            let mut job = cx.update(|cx| {
                let job = host.hold_card(cx, |cx| host.patch(42, 0, "B1", cx));
                host.patch(41, 0, "A1", cx);
                host.patch(41, 1, "A2", cx);
                job
            });
            let mut proposed = original();
            city(&mut proposed, 1, 1, "B1");
            let mut preview = proposed.clone();
            city(&mut preview, 0, 2, "A2");
            assert_eq!(cx.read(|cx| host.visible(cx)), preview);
            let row = menu.row("移除", cx);
            cx.update(|cx| assert!(host.bridge.desktop_picked(&row, cx)));
            preview.cards.remove("41").unwrap();
            assert_eq!(cx.read(|cx| host.visible(cx)), preview);
            let mut current = original();
            current.cards.items[1].frame.top = 160.0;
            host.external_edit(&original(), &current);
            assert_eq!(job.original, original());
            let result = host.write_waiting(&mut job, &current, &proposed, || {
                cx.update(|cx| notify(host, &current, replaced, cx));
            });
            assert_eq!(result, Ok(Written));
            let mut latest = current;
            city(&mut latest, 1, 1, "B1");
            let mut calls = vec![(Card(42, 1), Ok(Written))];
            if !replaced {
                latest.cards.remove("41").unwrap();
                calls.extend([(Card(41, 1), Ok(Written)), (Card(41, 2), Ok(Written)), (Remove(41), Ok(Written))]);
            }
            cx.update(|cx| {
                receipt(host, &job, result, cx);
                assert_eq!(host.visible(cx), latest);
            });
            host.check(cx, &calls, calls.len(), &latest);
            if replaced {
                cx.update(|cx| {
                    host.patch(41, 0, "new", cx);
                    receipt(host, &job, Ok(Conflict), cx);
                });
                city(&mut latest, 0, 1, "new");
                host.check(cx, &[(Card(41, 1), Ok(Written))], 1, &latest);
            }
            menu.host.close();
        }
    }
}

#[gpui::test]
fn a_waiting_author_edit_loses_its_dependents_but_keeps_the_other_position_and_patch(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.external(&original());
        let mut job = cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            let job = host.hold_card(cx, |cx| host.patch(41, 0, "A1", cx));
            host.patch(41, 1, "A2", cx);
            host.patch(42, 0, "B1", cx);
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 416.0);
            job
        });
        let mut proposed = original();
        city(&mut proposed, 0, 1, "A1");
        let result = host.write_waiting(&mut job, &original(), &proposed, || {
            cx.update(|cx| notify(&host, &original(), true, cx));
        });
        assert_eq!(result, Ok(Conflict));
        cx.update(|cx| receipt(&host, &job, result, cx));
        let mut latest = original();
        latest.cards.items[1].frame.left = 416.0;
        city(&mut latest, 1, 1, "B1");
        host.check(cx, &[
            (Card(41, 1), Ok(Conflict)), (Layout, Ok(Written)), (Card(42, 1), Ok(Written)),
        ], 2, &latest);
        host.close();
    }
}

#[gpui::test]
fn an_old_success_matching_the_new_copy_cannot_confirm_the_next_revision(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.external(&original());
        let mut job = cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            let job = host.hold_card(cx, |cx| host.patch(41, 0, "A1", cx));
            host.patch(41, 1, "old A2", cx);
            host.patch(42, 0, "B1", cx);
            job
        });
        let mut latest = original();
        city(&mut latest, 0, 1, "A1");
        let result = host.write_waiting(&mut job, &original(), &latest, || {});
        assert_eq!(result, Ok(Written));
        host.stored(&[(Card(41, 1), Ok(Written))], 1, &latest);
        let mut missing = latest.clone();
        missing.cards.remove("41").unwrap();
        host.external_edit(&latest, &missing);
        cx.update(|cx| host.bridge.set_desktop(missing, cx));
        host.external(&latest);
        cx.update(|cx| {
            host.bridge.set_desktop(latest.clone(), cx);
            receipt(&host, &job, result, cx);
            receipt(&host, &job, Ok(Conflict), cx);
        });
        city(&mut latest, 1, 1, "B1");
        host.check(cx, &[(Card(42, 1), Ok(Written))], 1, &latest);
        cx.update(|cx| host.patch(41, 1, "new A2", cx));
        city(&mut latest, 0, 2, "new A2");
        host.check(cx, &[(Card(41, 2), Ok(Written))], 1, &latest);
        host.close();
    }
}

#[gpui::test]
fn the_first_edit_on_a_card_that_came_back_during_a_write_is_saved(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.external(&original());
        let mut job = cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            host.hold_card(cx, |cx| host.patch(41, 0, "A1", cx))
        });
        let mut latest = original();
        city(&mut latest, 0, 1, "A1");
        let result = host.write_waiting(&mut job, &original(), &latest, || {});
        assert_eq!(result, Ok(Written));
        host.stored(&[(Card(41, 1), Ok(Written))], 1, &latest);
        let mut missing = latest.clone();
        missing.cards.remove("41").unwrap();
        host.external_edit(&latest, &missing);
        cx.update(|cx| host.bridge.set_desktop(missing, cx));
        host.external(&latest);
        cx.update(|cx| {
            host.bridge.set_desktop(latest.clone(), cx);
            host.patch(41, 1, "A2", cx);
            receipt(&host, &job, result, cx);
        });
        city(&mut latest, 0, 2, "A2");
        host.check(cx, &[(Card(41, 2), Ok(Written))], 1, &latest);
        host.close();
    }
}

#[gpui::test]
fn a_new_chain_can_start_before_the_old_menu_receipt_for_the_same_number(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::open(kind, cx);
        let host = &menu.host;
        let off = menu.row("点穿", cx);
        let mut job = cx.update(|cx| {
            let job = host.hold_card(cx, |cx| assert!(host.bridge.desktop_picked(&off, cx)));
            let before = host.visible(cx);
            let approval = super::super::menu::Approval::simulated_enable(&host.bridge, before.cards.get("41").unwrap());
            {
                let mut desks = host.bridge.desktop.borrow_mut();
                let desk = desks.as_mut().unwrap();
                let Write::Source(source) = &desk.write else { panic!() };
                assert!(desk.state.select(&before, &original(), approval, source.as_ref()));
            }
            host.layout(cx, |saved| *saved = original());
            job
        });
        let mut proposed = original();
        assert!(proposed.cards.set_click_through("41", false));
        let result = host.write_waiting(&mut job, &original(), &proposed, || {
            cx.update(|cx| notify(host, &original(), true, cx));
        });
        assert_eq!(result, Ok(Conflict));
        cx.update(|cx| host.patch(41, 0, "fresh", cx));
        let fresh = menu.row("点穿", cx);
        city(&mut proposed, 0, 1, "fresh");
        cx.update(|cx| {
            assert!(host.bridge.desktop_picked(&fresh, cx));
            assert_eq!(host.visible(cx), proposed);
            receipt(host, &job, result, cx);
            assert_eq!(host.visible(cx), proposed);
        });
        host.check(cx, &[
            (Through(41, false), Ok(Conflict)), (Card(41, 1), Ok(Written)), (Through(41, false), Ok(Written)),
        ], 2, &proposed);
        menu.host.close();
    }
}

#[gpui::test]
fn a_failed_restore_keeps_an_independent_author_edit_on_the_same_live_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let menu = Menu::open(kind, cx);
        let host = &menu.host;
        let off = menu.row("点穿", cx);
        host.fail_next();
        cx.update(|cx| {
            assert!(host.bridge.desktop_picked(&off, cx));
            host.patch(41, 0, "A1", cx);
        });
        let mut latest = original();
        city(&mut latest, 0, 1, "A1");
        host.check(cx, &[
            (Through(41, false), Err("disk full".into())), (Card(41, 1), Ok(Written)),
        ], 1, &latest);
        menu.host.close();
    }
}

#[gpui::test]
fn a_replacement_seen_only_in_the_siblings_raw_read_invalidates_the_original_edit(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.external(&original());
        let mut other = original();
        other.cards.items[0].widget = "calendar".into();
        cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            let send = host.hold(cx, |saved| city(saved, 0, 1, "old A1"));
            host.external(&other);
            host.patch(42, 0, "B1", cx);
            host.external(&original());
            send(cx);
        });
        let mut latest = original();
        city(&mut latest, 1, 1, "B1");
        host.check(cx, &[(Card(42, 1), Ok(Written))], 1, &latest);
        host.close();
    }
}

#[gpui::test]
fn a_fresh_identical_notification_after_unreadable_confirmation_allows_retry(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.external(&original());
        let mut job = cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            host.hold_card(cx, |cx| host.patch(41, 0, "old A1", cx))
        });
        let mut proposed = original();
        city(&mut proposed, 0, 1, "old A1");
        let result = host.write_waiting(&mut job, &original(), &proposed, || {
            cx.update(|cx| notify(&host, &original(), true, cx));
        });
        assert_eq!(result, Ok(Conflict));
        host.fail_read();
        cx.update(|cx| receipt(&host, &job, result, cx));
        host.check(cx, &[(Card(41, 1), Ok(Conflict))], 0, &original());
        cx.update(|cx| {
            host.bridge.set_desktop(original(), cx);
            host.patch(41, 0, "new A1", cx);
        });
        city(&mut proposed, 0, 1, "new A1");
        host.check(cx, &[(Card(41, 1), Ok(Written))], 1, &proposed);
        host.close();
    }
}
