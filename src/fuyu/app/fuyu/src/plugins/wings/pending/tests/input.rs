use std::path::PathBuf;

use app_kit::text::Span;
use app_shell_core::arbiter::lane::Lane;
use app_shell_ui::LineEntry;
use fuyu_api::{Frame, Inbound, Surface};
use fuyu_view::{Action, Amount, column, list, progress};
use serde_json::json;

use super::*;

fn page(key: &str) -> At {
    At::of(Point::IslandPage, key).unwrap()
}

fn files(name: &str) -> Vec<PathBuf> {
    vec![PathBuf::from(format!("{name}.txt"))]
}

fn inputs(
    cx: &mut TestAppContext,
    expected: &[&str],
    run: impl Fn(&Rig, WingEdge, &SharedString, &SharedString, &mut TestAppContext),
) {
    with_plugins(cx, |world, runtime, cx| {
        for (first, other) in [(RUST, NODE), (NODE, RUST)] {
            for edge in WingEdge::BOTH {
                let rig = Rig::new(world, cx);
                rig.dock(first, edge, cx);
                cx.update(|cx| {
                    let mut settings = rig.bridge.wings.settings.borrow().clone();
                    settings.takes_files = true;
                    settings.side_mut(edge).pinned = true;
                    settings.side_mut(edge).last_page = Some(first.into());
                    rig.bridge.set_wings(settings, cx);
                });
                rig.screen(cx);
                rig.expect(edge, first, cx);
                run(&rig, edge, &first.into(), &other.into(), cx);

                for key in [first, other] {
                    let at = page(key);
                    runtime.block_on(world.kernel.render(&at.plugin, at.surface, Frame::new(400, 300, false))).unwrap();
                }
                let acts: Vec<_> = fake::lock(&world.fakes.heard).drain(..).filter_map(|(plugin, text)| {
                    let Inbound::Act { surface, act, .. } = serde_json::from_str(&text).unwrap() else { return None };
                    assert_eq!(plugin, page(first).plugin);
                    assert_eq!(surface, Surface::page("main"));
                    Some((act.action, act.list, act.value))
                }).collect();
                let wanted: Vec<_> = expected.iter().flat_map(|name| [
                    (Action::of(&("import", name)), Some("items".into()), Some(json!([format!("{name}.txt")]))),
                    (Action::of(name), None, None),
                ]).collect();
                assert_eq!(acts, wanted, "{edge:?} {first}");
            }
        }
    });
}

impl Rig {
    fn host(&self, edge: WingEdge) -> &dyn WingHost {
        match edge {
            Left => self.left.as_ref(),
            Right => self.right.as_ref(),
        }
    }

    fn dock(&self, key: &str, edge: WingEdge, cx: &mut TestAppContext) {
        self.island.update(cx, |island, _, cx| {
            let mut layout = self.bridge.tray_layout.borrow().clone();
            layout.set_dock(key, edge.dock());
            self.bridge.set_tray_layout(layout.clone(), cx);
            island.set_settings(IslandSettings { layout, ..IslandSettings::default() }, cx);
        }).unwrap();
    }

    fn draw(&self, key: &SharedString, back: &str, cx: &mut TestAppContext) {
        self.draw_progress(key, back, 0.0, cx);
    }

    fn draw_progress(&self, key: &SharedString, back: &str, amount: f64, cx: &mut TestAppContext) {
        let at = page(key);
        let owner = self.bridge.owners.borrow()[&at];
        owner.update(cx, |_, window, cx| {
            let mut items = list("items", 0);
            items.takes = true;
            items.on_files = Action::of(&("import", back));
            let tree = column([items]).push(progress("收件", Amount::Value(amount))).on_escape(back);
            self.bridge.draw(&at, tree.into(), window, cx);
            assert!(self.bridge.takes_files(key, cx));
            assert_eq!(self.bridge.escapes.borrow().get(&at), Some(&Action::of(&back)));
        }).unwrap();
    }

    fn unfold(&self, edge: WingEdge, key: &SharedString, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| {
            assert!(!island.is_open());
            let entry = self.wing(edge).read(cx).active().unwrap().clone();
            assert_eq!(entry.key, *key);
            island.set_lines(vec![LineEntry {
                key: "urgent".into(),
                plugin: entry.plugin,
                spans: vec![Span::new("等你确认")],
                lane: Lane::NeedsYou,
                revision: 1,
                page: Some(key.clone()),
                ..LineEntry::default()
            }], cx);
            island.unfold(OpenedBy::Click, window, cx);
            assert_eq!(island.active_page(), Some(key));
            assert!(self.host(edge).takes_files(key, cx));
        }).unwrap();
    }

    #[track_caller]
    fn rejected(&self, host: &dyn WingHost, key: &SharedString, cx: &mut App) {
        let at = page(key);
        let count = self.bridge.escaped(&at);
        let action = self.bridge.escapes.borrow().get(&at).cloned();
        assert!(!host.takes_files(key, cx));
        host.files_dropped(key, files("stale"), cx);
        assert!(!self.bridge.dropped.borrow().contains_key(&at));
        assert!(!host.escape(key, cx));
        assert_eq!(self.bridge.escapes.borrow().get(&at), action.as_ref());
        assert_eq!(self.bridge.escaped(&at), count);
    }

    #[track_caller]
    fn accepted(&self, host: &dyn WingHost, key: &SharedString, name: &str, before: u64, cx: &mut App) {
        let at = page(key);
        assert_eq!(self.bridge.escaped(&at), before);
        assert!(host.takes_files(key, cx));
        host.files_dropped(key, files(name), cx);
        assert!(!self.bridge.dropped.borrow().contains_key(&at));
        assert!(host.escape(key, cx));
        assert!(!host.escape(key, cx));
        assert_eq!(self.bridge.escaped(&at), before + 1);
    }
}

#[gpui::test]
fn the_island_takes_the_urgent_page_before_the_old_drawer_reports_hiding(cx: &mut TestAppContext) {
    inputs(cx, &["island", "returned"], |rig, edge, key, other, cx| {
        let old = rig.shown(key).unwrap();
        let host = rig.host(edge);
        rig.draw(key, "wing", cx);
        rig.unfold(edge, key, cx);
        rig.island.update(cx, |island, window, cx| {
            let entry = rig.wing(edge).read(cx).active().unwrap().clone();
            assert_eq!(island.active_page(), Some(&entry.key));
            assert_eq!(rig.shown(key), Some(old));
            drop(rig.bridge.page(&entry, size(px(640.0), px(560.0)), window, cx));
            assert_eq!(rig.shown(key), None);
            assert_eq!(rig.bridge.owners.borrow()[&page(key)], window.window_handle());
            host.files_dropped(key, files("prechecked"), cx);
            assert!(!rig.bridge.dropped.borrow().contains_key(&page(key)));
            rig.rejected(host, key, cx);
        }).unwrap();
        rig.draw(key, "island", cx);
        cx.update(|cx| {
            rig.wing(edge).update(cx, |wing, cx| {
                assert!(wing.is_open());
                assert_eq!(wing.active().unwrap().key, *key);
                rig.rejected(host, key, cx);
            });
            host.window_lost(key, old, cx);
            assert_eq!(rig.bridge.escaped(&page(key)), 0);
            assert!(rig.bridge.takes_files(key, cx));
            rig.bridge.files_dropped(key, files("island"), cx);
            assert!(rig.bridge.escape(key, cx));
            assert!(!rig.bridge.escape(key, cx));
            assert_eq!(rig.bridge.escaped(&page(key)), 1);
        });
        rig.island.update(cx, |island, window, cx| island.fold(window, cx)).unwrap();
        rig.dock(other, edge, cx);
        cx.update(|cx| rig.click(other, cx));
        rig.expect(edge, other, cx);
        cx.update(|cx| rig.click(key, cx));
        rig.expect(edge, key, cx);
        assert_eq!(rig.shown(key), Some(old));
        rig.draw(key, "returned", cx);
        cx.update(|cx| rig.accepted(host, key, "returned", 1, cx));
    });
}

#[gpui::test]
fn choosing_a_page_without_drawing_it_keeps_the_wing_and_its_latest_progress(cx: &mut TestAppContext) {
    inputs(cx, &["progress"], |rig, edge, key, _, cx| {
        let before = rig.shown(key).unwrap();
        rig.draw(key, "initial", cx);
        rig.unfold(edge, key, cx);
        rig.draw_progress(key, "progress", 0.5, cx);
        assert_eq!(rig.shown(key), Some(before));
        cx.update(|cx| rig.wing(edge).update(cx, |_, cx| {
            rig.accepted(rig.host(edge), key, "progress", 0, cx);
        }));
    });
}

#[gpui::test]
fn namesakes_and_moving_the_page_only_route_input_to_the_reported_side(cx: &mut TestAppContext) {
    inputs(cx, &["first", "moved", "back"], |rig, edge, key, other, cx| {
        let opposite = if edge == Left { Right } else { Left };
        rig.dock(other, opposite, cx);
        cx.update(|cx| rig.click(other, cx));
        rig.expect(opposite, other, cx);
        let original = rig.shown(key).unwrap();
        let beside = rig.shown(other).unwrap();
        assert_ne!(original, beside);
        rig.draw(key, "first", cx);
        rig.draw(other, "namesake", cx);
        cx.update(|cx| {
            let title = |side| rig.wing(side).read(cx).active().unwrap().title.clone();
            assert_eq!(title(edge), title(opposite));
            rig.rejected(rig.host(edge), other, cx);
            rig.rejected(rig.host(opposite), key, cx);
            rig.accepted(rig.host(edge), key, "first", 0, cx);
        });
        for (side, previous, window, name, count) in [
            (opposite, edge, beside, "moved", 1),
            (edge, opposite, original, "back", 2),
        ] {
            rig.dock(key, side, cx);
            cx.update(|cx| rig.click(key, cx));
            rig.expect(side, key, cx);
            assert_eq!(rig.shown(key), Some(window));
            rig.draw(key, name, cx);
            cx.update(|cx| {
                rig.rejected(rig.host(previous), key, cx);
                rig.accepted(rig.host(side), key, name, count, cx);
            });
        }
    });
}

#[gpui::test]
fn closing_and_losing_the_drawer_require_a_new_report_even_for_the_same_key(cx: &mut TestAppContext) {
    inputs(cx, &["reopened", "recreated"], |rig, edge, key, _, cx| {
        let host = rig.host(edge);
        let old = rig.shown(key).unwrap();
        rig.draw(key, "initial", cx);
        cx.update(|cx| rig.wing(edge).update(cx, SideWing::close));
        cx.run_until_parked();
        assert_eq!(rig.shown(key), None);
        cx.update(|cx| {
            rig.rejected(host, key, cx);
            rig.click(key, cx);
            rig.rejected(host, key, cx);
        });
        rig.expect(edge, key, cx);
        assert_eq!(rig.shown(key), Some(old));
        rig.draw(key, "reopened", cx);
        cx.update(|cx| rig.accepted(host, key, "reopened", 0, cx));
        old.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        assert_eq!(rig.shown(key), None);
        cx.update(|cx| {
            rig.click(key, cx);
            rig.rejected(host, key, cx);
        });
        rig.expect(edge, key, cx);
        assert_ne!(rig.shown(key).unwrap(), old);
        rig.draw(key, "recreated", cx);
        cx.update(|cx| {
            host.window_lost(key, old, cx);
            rig.accepted(host, key, "recreated", 1, cx);
        });
    });
}

#[gpui::test]
fn an_old_attachment_cannot_consume_or_overwrite_the_rebuilt_sides_report(cx: &mut TestAppContext) {
    inputs(cx, &["rebuilt"], |rig, edge, key, _, cx| {
        let old = rig.shown(key).unwrap();
        let previous = rig.wing(edge);
        let new = cx.update(|cx| {
            let mut settings = rig.bridge.wings.settings.borrow().clone();
            settings.side_mut(edge).on = false;
            rig.bridge.set_wings(settings.clone(), cx);
            let new = attach(&rig.bridge, rig.desktop.clone(), edge, cx);
            settings.side_mut(edge).on = true;
            rig.bridge.set_wings(settings, cx);
            rig.click(key, cx);
            new
        });
        rig.expect(edge, key, cx);
        assert_ne!(rig.wing(edge).entity_id(), previous.entity_id());
        assert_ne!(rig.shown(key).unwrap(), old);
        rig.draw(key, "rebuilt", cx);
        cx.update(|cx| {
            rig.host(edge).window_lost(key, old, cx);
            previous.update(cx, |_, cx| rig.rejected(rig.host(edge), key, cx));
            rig.accepted(new.as_ref(), key, "rebuilt", 0, cx);
        });
    });
}

#[gpui::test]
fn neither_a_report_nor_a_stale_drawer_record_can_stand_in_for_the_owner(cx: &mut TestAppContext) {
    inputs(cx, &["current"], |rig, edge, key, _, cx| {
        let host = rig.host(edge);
        let at = page(key);
        let drawer = rig.shown(key).unwrap();
        rig.draw(key, "current", cx);
        cx.update(|cx| {
            let show = |window| rig.bridge.wings.shown.borrow_mut().get_mut(&at).unwrap().window = window;
            rig.bridge.owners.borrow_mut().insert(at.clone(), rig.island.into());
            rig.rejected(host, key, cx);
            show(rig.island.into());
            rig.rejected(host, key, cx);
            rig.bridge.owners.borrow_mut().insert(at.clone(), drawer);
            rig.rejected(host, key, cx);
            show(drawer);
            rig.accepted(host, key, "current", 0, cx);
        });
    });
}

#[gpui::test]
fn home_keeps_its_edit_exit_and_does_not_queue_a_page_drop(cx: &mut TestAppContext) {
    both(cx, |rig, _, _, cx| {
        rig.screen(cx);
        cx.update(|cx| rig.click(HOME, cx));
        rig.expect(Left, HOME, cx);
        let key = SharedString::from(HOME);
        let board = rig.bridge.board().unwrap();
        cx.update(|cx| {
            board.update(cx, |board, cx| board.edit(true, cx));
            assert!(board.read(cx).is_editing());
            rig.wing(Left).update(cx, |_, cx| {
                assert!(!rig.left.takes_files(&key, cx));
                rig.left.files_dropped(&key, files("blank"), cx);
                assert!(rig.left.escape(&key, cx));
                assert!(!rig.left.escape(&key, cx));
            });
            assert!(!board.read(cx).is_editing());
            assert!(rig.bridge.dropped.borrow().is_empty());
            assert_eq!(rig.bridge.escaped(&page(HOME)), 0);
        });
    });
}
