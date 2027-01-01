use app_kit::input::{Input as Editor, InputSent};
use fuyu_view::{Input, InputKind, SendWhen};
use std::time::Duration;

use super::*;

mod ownership;
mod replies;

fn key(id: u32) -> String {
    format!("field-{id}")
}

fn field(id: u32) -> Input {
    input(key(id), format!("备注 {id}")).send(SendWhen::Enter).on(("write", id))
}

fn record(id: u32, field: Input) -> Row {
    row_item(format!("r{id}"), "同名记录").extra(field)
}

fn batch(from: u32, id: u32) -> Vec<Row> {
    let mut rows = segment(from, id);
    rows[0] = record(id, field(id));
    rows
}

fn start(page: &mut Page, grid: bool, rows: &[(u32, &str)], window: &mut Window, cx: &mut Context<Page>) {
    page.set(items(grid, 120).into(), window, cx);
    for &(id, draft) in rows {
        assert!(page.put_rows("items", id, batch(id, id), window, cx));
        let editor = page.input(&key(id)).unwrap();
        editor.update(cx, |editor, cx| editor.insert(draft.to_owned(), window, cx));
        assert_eq!(text(page, &key(id), cx), draft);
    }
}

fn check_action(actions: &Actions, row: &str, action: Action, words: &str) {
    let sent = actions.take();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].list.as_deref(), Some("items"));
    assert_eq!(sent[0].row.as_deref(), Some(row));
    assert_eq!(sent[0].action, action);
    assert_eq!(sent[0].value, Some(json!(words)));
}

fn enter(editor: &Entity<Editor>, words: &str, cx: &mut Context<Page>) {
    editor.update(cx, |_, cx| cx.emit(InputSent::Entered(words.to_owned().into())));
}

#[gpui::test]
fn either_half_of_a_swap_can_return_first_in_just_one_window(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for first in [0, 40] {
            let (other, other_actions, second) = open(cx);
            second.update(|window, cx| other.update(cx, |page, cx| {
                start(page, grid, &[(0, "c"), (40, "")], window, cx);
            }));
            let (view, actions, here) = open(cx);
            let missing = first;
            let arrived = 40 - first;
            let old = here.update(|window, cx| view.update(cx, |page, cx| {
                start(page, grid, &[(0, "a"), (40, "b")], window, cx);
                page.input(&key(missing)).unwrap()
            }));
            here.update(|window, cx| view.update(cx, |page, cx| {
                assert!(page.rows_changed("items", cx));
                assert!(page.put_rows("items", first, batch(first, arrived), window, cx));
                assert_segment(page, first, arrived);
                assert!(page.input(&key(missing)).is_none());
                assert_eq!(text(page, &key(arrived), cx), if arrived == 0 { "a" } else { "b" });
                assert_eq!(other.read(cx).input(&key(0)).unwrap().read(cx).text(cx), "c");
                page.shared.hand_over();
                enter(&old, "过期", cx);
            }));
            assert!(actions.borrow().is_empty());
            here.update(|window, cx| view.update(cx, |page, cx| {
                assert!(page.put_rows("items", arrived, batch(arrived, missing), window, cx));
                assert_segment(page, arrived, missing);
                assert_eq!(text(page, &key(0), cx), "a");
                assert_eq!(text(page, &key(40), cx), "b");
                assert_eq!(other.read(cx).input(&key(0)).unwrap().read(cx).text(cx), "c");
                enter(&old, "过期", cx);
            }));
            here.run_until_parked();
            assert!(actions.borrow().is_empty());
            for (id, words) in [(0, "a"), (40, "b")] {
                here.update(|_, cx| view.update(cx, |page, cx| enter(&page.input(&key(id)).unwrap(), words, cx)));
                check_action(&actions, &format!("r{id}"), field(id).on, words);
            }
            assert!(other_actions.borrow().is_empty());
        }
    }
}

#[gpui::test]
fn all_six_controlled_orders_keep_each_draft_through_a_rotation(cx: &mut TestAppContext) {
    for grid in [false, true] {
        for order in [[0, 40, 80], [0, 80, 40], [40, 0, 80], [40, 80, 0], [80, 0, 40], [80, 40, 0]] {
            let (view, actions, cx) = open(cx);
            cx.update(|window, cx| view.update(cx, |page, cx| {
                let drafts = [(0, "a"), (40, "b"), (80, "三")];
                start(page, grid, &drafts, window, cx);
                assert!(page.rows_changed("items", cx));
                let mut received = Vec::new();
                for from in order {
                    let moved = (from + 40) % 120;
                    assert!(page.put_rows("items", from, batch(from, moved), window, cx));
                    assert_segment(page, from, moved);
                    received.push(from);
                    for (id, words) in drafts {
                        if received.contains(&id) && !received.contains(&((id + 80) % 120)) {
                            assert!(page.input(&key(id)).is_none());
                        } else {
                            assert_eq!(text(page, &key(id), cx), words, "{grid} {order:?} {from} {id}");
                        }
                    }
                    assert!(actions.borrow().is_empty());
                }
                assert!(page.list_ends().unwrap()[0].last_loaded);
            }));
        }
    }
}

fn pause(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

fn focus_first(view: &Entity<Page>, cx: &mut VisualTestContext) -> Entity<Editor> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let editor = cx.update(|window, cx| {
        let editor = view.read(cx).input(&key(0)).unwrap();
        editor.update(cx, |input, cx| input.focus(window, cx));
        editor
    });
    cx.run_until_parked();
    assert!(cx.update(|window, cx| editor.read(cx).is_focused(window, cx)));
    editor
}

#[gpui::test]
fn a_cleared_field_loses_focus_but_its_first_real_enter_submits_the_empty_draft(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.simulate_resize(size(px(460.0), px(500.0)));
        cx.simulate_accessibility_activation();
        let row = || record(0, field(0).value("原").submit("save"));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 120).into(), window, cx);
            assert!(page.put_rows("items", 0, vec![row()], window, cx));
        }));
        let old = focus_first(&view, cx);
        cx.simulate_keystrokes("end");
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| old.read(cx).text(cx)), "");
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, vec![row_item("new", "新记录")], window, cx));
            assert!(page.input(&key(0)).is_none());
            page.shared.hand_over();
        }));
        cx.update(|window, cx| window.blur(cx));
        pause(cx);
        assert!(actions.borrow().is_empty());
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 1, vec![row()], window, cx));
            let new = page.input(&key(0)).unwrap();
            assert_ne!(old.entity_id(), new.entity_id());
            assert!(!new.read(cx).is_focused(window, cx));
            assert_eq!(new.read(cx).text(cx), "");
        }));
        pause(cx);
        assert!(actions.borrow().is_empty());
        focus_first(&view, cx);
        cx.simulate_keystrokes("enter");
        pause(cx);
        check_action(&actions, "r0", Action::of(&"save"), "");
    }
}

#[gpui::test]
fn a_pause_cannot_fire_while_absent_or_on_return_and_the_next_press_flushes_once(cx: &mut TestAppContext) {
    for grid in [false, true] {
        let (view, actions, cx) = open(cx);
        cx.simulate_resize(size(px(460.0), px(500.0)));
        let row = || record(0, field(0).send(SendWhen::Pause));
        cx.update(|window, cx| view.update(cx, |page, cx| {
            page.set(items(grid, 120).into(), window, cx);
            assert!(page.put_rows("items", 0, vec![row()], window, cx));
        }));
        let old = focus_first(&view, cx);
        cx.simulate_input("a");
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| old.read(cx).text(cx)), "a");
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 0, vec![row_item("x", "新记录")], window, cx));
            page.shared.hand_over();
            enter(&old, "迟交", cx);
        }));
        cx.update(|window, cx| window.blur(cx));
        pause(cx);
        assert!(actions.borrow().is_empty());
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.put_rows("items", 40, vec![row()], window, cx));
            old.update(cx, |old, cx| {
                old.set_text("迟回旧值", window, cx);
                cx.emit(InputSent::Text("迟回旧值".into()));
            });
        }));
        pause(cx);
        assert!(actions.borrow().is_empty());
        cx.update(|_, cx| view.update(cx, |page, _| {
            page.shared.hand_over();
            page.shared.hand_over();
        }));
        check_action(&actions, "r0", field(0).on, "a");
        cx.update(|window, cx| view.update(cx, |page, cx| {
            assert!(page.rows_changed("items", cx));
            assert!(page.put_rows("items", 40, vec![row_item("y", "另一条")], window, cx));
            assert!(page.put_rows("items", 0, vec![row()], window, cx));
            assert_eq!(text(page, &key(0), cx), "");
            page.shared.hand_over();
        }));
        assert!(actions.borrow().is_empty());
    }
}
