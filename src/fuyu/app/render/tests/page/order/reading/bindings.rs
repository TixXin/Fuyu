use fuyu_view::{List, Node, TableCell, column, moment, row, row_item, table, table_column, table_row, timeline};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, set, show};
use super::{at, down, frame, from_wire, middle, pressed, reveal, revoke, save, up};

#[gpui::test]
fn a_pressed_button_survives_progress_but_cannot_change_actions(cx: &mut TestAppContext) {
    for slot in ["root", "stack", "content"] {
        let (page, told, cx) = show(cx, at(slot, save("")));
        reveal(slot, cx);
        let position = middle(cx, "允许");
        cx.simulate_event(down(position));
        page.update(cx, |page, cx| page.set_read(true, cx));
        let next = if slot == "stack" { frame(from_wire(""), 0.8) } else { at(slot, from_wire("")) };
        set(&page, cx, next);
        cx.simulate_event(up(position));
        assert_eq!(told.take(), [pressed()], "{slot}");
        cx.wait(300);
        let position = middle(cx, "允许");
        cx.simulate_event(down(position));
        set(&page, cx, at(slot, save("").on("other")));
        cx.simulate_event(up(position));
        assert!(told.take().is_empty(), "{slot}");
        reveal(slot, cx);
        cx.press(Role::Button, "允许");
        assert_eq!(told.take(), [json!({ "action": "\"other\"" })]);
    }
}

#[gpui::test]
fn an_intermediate_disabled_declaration_expires_the_confirmation_without_a_frame(cx: &mut TestAppContext) {
    for slot in ["root", "stack", "content"] {
        let body = |disabled| at(slot, save("").disabled(disabled).confirm("再按一次"));
        let (page, told, cx) = show(cx, body(false));
        reveal(slot, cx);
        cx.press(Role::Button, "允许");
        cx.wait(300);
        let position = middle(cx, "再按一次");
        cx.simulate_event(down(position));
        cx.update(|window, cx| page.update(cx, |page, cx| {
            page.set(body(true), window, cx);
            page.set(body(false), window, cx);
        }));
        cx.redraw();
        cx.simulate_event(up(position));
        assert!(told.take().is_empty());
        reveal(slot, cx);
        cx.press(Role::Button, "允许");
        assert!(told.take().is_empty());
        cx.wait(300);
        cx.press(Role::Button, "再按一次");
        assert_eq!(told.take(), [pressed()]);
    }
}

#[gpui::test]
fn an_indistinguishable_neighbour_cannot_inherit_a_confirmation(cx: &mut TestAppContext) {
    let same = || save("").confirm("确认");
    let (page, told, cx) = show(cx, column([same(), same()]));
    cx.press(Role::Button, "允许");
    cx.need(Role::Button, "确认");
    cx.wait(300);
    set(&page, cx, column([same()]));
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(300);
    cx.press(Role::Button, "确认");
    assert_eq!(told.take(), [pressed()]);
}

#[gpui::test]
fn a_new_click_keeps_the_row_in_a_list_table_or_timeline(cx: &mut TestAppContext) {
    let bodies = [
        Node::from(List::of("items", [row_item("one", "条目").trail(save(""))])),
        table("items", [table_column("action", "操作")]).rows([
            table_row("one", [TableCell::default().node(column([save("")]))]),
        ]).into(),
        timeline("items", [moment("one", 1_800_000_000_000, "会议").button(save(""))]).hide_now().into(),
    ];
    for body in bodies {
        let (page, told, cx) = show(cx, body);
        let position = middle(cx, "允许");
        cx.simulate_event(down(position));
        revoke(&page, cx);
        cx.simulate_event(up(position));
        assert!(told.take().is_empty());
        cx.press(Role::Button, "允许");
        assert_eq!(told.take(), [json!({ "action": "\"saved\"", "list": "items", "row": "one" })]);
    }
}

#[gpui::test]
fn a_copied_cell_cannot_finish_an_ambiguous_confirmation_after_a_branch_is_removed(cx: &mut TestAppContext) {
    let body = |both| {
        let branch = |key| column([save("").confirm("确认")]).key(key);
        let mut buttons = row([branch("left")]);
        if both {
            buttons = buttons.push(branch("right"));
        }
        table("items", [table_column("action", "操作")]).rows([
            table_row("one", [TableCell::default().node(buttons)]),
        ])
    };
    let (page, told, cx) = show(cx, body(true));
    cx.press(Role::Button, "允许");
    cx.need(Role::Button, "确认");
    cx.wait(300);
    set(&page, cx, body(false));
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(300);
    cx.press(Role::Button, "确认");
    assert_eq!(told.take(), [json!({ "action": "\"saved\"", "list": "items", "row": "one" })]);
}

#[gpui::test]
fn another_row_can_refresh_but_a_withdrawn_row_cannot_reuse_its_question(cx: &mut TestAppContext) {
    let one = || row_item("one", "条目").trail(save("").confirm("确认"));
    let two = || row_item("two", "另一条");
    let (page, told, cx) = show(cx, List::of("items", [one(), two()]));
    cx.press(Role::Button, "允许");
    cx.wait(300);
    cx.update(|window, cx| page.update(cx, |page, cx| {
        assert!(page.put_rows("items", 1, vec![two()], window, cx));
    }));
    cx.need(Role::Button, "确认");
    cx.update(|window, cx| page.update(cx, |page, cx| {
        assert!(page.rows_changed("items", cx));
        assert!(page.put_rows("items", 0, vec![one(), two()], window, cx));
    }));
    cx.press(Role::Button, "允许");
    assert!(told.take().iter().all(|event| event.get("rows").is_some()));
    cx.wait(300);
    cx.press(Role::Button, "确认");
    assert_eq!(told.take(), [json!({ "action": "\"saved\"", "list": "items", "row": "one" })]);
}
