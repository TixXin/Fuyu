use app_render::Page;
use fuyu_view::{List, Node, Row, button, column, input, list, row_item, text, toggle};
use gpui::{Entity, Role, TestAppContext, VisualTestContext};
use serde_json::json;

use crate::support::{Seen, set, show};

fn numbered(from: u32, to: u32) -> Vec<Row> {
    (from..to).map(|at| row_item(format!("r{at}"), format!("第 {at} 行")).on(format!("open {at}"))).collect()
}

fn put(page: &Entity<Page>, cx: &mut VisualTestContext, id: &str, from: u32, rows: Vec<Row>) -> bool {
    let done = cx.update(|window, cx| page.update(cx, |page, cx| page.put_rows(id, from, rows, window, cx)));
    cx.run_until_parked();
    cx.redraw();
    done
}

#[gpui::test]
fn a_long_list_asks_for_the_rows_it_shows(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([list("history", 5000)]));
    cx.redraw();
    let asked = told.take();
    assert!(asked.contains(&json!({ "rows": "history", "from": 0, "to": 40 })), "{asked:?}");
    assert!(asked.iter().all(|ask| ask["to"].as_u64().is_some_and(|to| to <= 120)), "{asked:?}");
    assert!(put(&page, cx, "history", 0, numbered(0, 40)));
    cx.press(Role::ListItem, "第 1 行");
    assert_eq!(told.take(), [json!({ "action": "\"open 1\"", "list": "history", "row": "r1" })]);
    set(&page, cx, column([list("history", 5000)]));
    cx.redraw();
    let again = told.take();
    assert!(again.contains(&json!({ "rows": "history", "from": 0, "to": 40 })), "{again:?}");
    assert!(cx.update(|_, cx| page.update(cx, |page, cx| page.rows_changed("history", cx))));
    cx.run_until_parked();
    cx.redraw();
    assert!(!told.take().is_empty());
    assert!(!put(&page, cx, "missing", 0, numbered(0, 1)));
}

#[gpui::test]
fn what_is_done_inside_a_row_says_which_row(cx: &mut TestAppContext) {
    let rows = [
        row_item("a", "甲").lead(toggle("完成甲", false).on("done")).button(button("删甲").on("drop")),
        row_item("b", "乙").lead(toggle("完成乙", true).on("done")).trail(button("星乙").on("star")),
    ];
    let (_, told, cx) = show(cx, column([List::of("todos", rows)]));
    cx.press(Role::Switch, "完成乙");
    assert_eq!(told.take(), [json!({ "action": "\"done\"", "list": "todos", "row": "b", "value": false })]);
    cx.press(Role::Button, "星乙");
    assert_eq!(told.take(), [json!({ "action": "\"star\"", "list": "todos", "row": "b" })]);
}

#[gpui::test]
fn a_box_inside_a_row_is_kept_with_the_row(cx: &mut TestAppContext) {
    let with_box = |key: &str| {
        let mut row = row_item("a", "甲");
        row.extra = Some(Box::new(Node::from(input(key, "回复").on("reply"))));
        row
    };
    let (page, told, cx) = show(cx, column([list("chats", 1)]));
    assert!(put(&page, cx, "chats", 0, vec![with_box("reply-a")]));
    told.take();
    cx.press(Role::TextInput, "回复");
    cx.simulate_input("好");
    cx.wait(400);
    assert_eq!(told.take(), [json!({ "action": "\"reply\"", "list": "chats", "row": "a", "value": "好" })]);
    assert!(put(&page, cx, "chats", 0, vec![with_box("reply-a")]));
    assert_eq!(cx.update(|_, cx| page.read(cx).input("reply-a").map(|input| input.read(cx).text(cx).to_string())), Some("好".to_owned()));
    assert!(put(&page, cx, "chats", 0, vec![row_item("a", "甲")]));
    assert!(cx.update(|_, cx| page.read(cx).input("reply-a").is_none()));
}

#[gpui::test]
fn a_list_the_tree_dropped_is_let_go_and_an_empty_one_shows_its_node(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([list("history", 0).empty(column([Node::from(text("还没复制过")), button("去设置").on("setup").into()]))]));
    cx.need(Role::Label, "还没复制过");
    cx.press(Role::Button, "去设置");
    assert_eq!(told.take(), [json!({ "action": "\"setup\"" })]);
    let weak = cx.update(|_, cx| page.read(cx).list("history").expect("the list is kept").downgrade());
    set(&page, cx, column([text("换了页")]));
    cx.redraw();
    assert!(weak.upgrade().is_none());
}

#[gpui::test]
fn a_list_is_read_out_by_its_name(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, column([list("history", 3).name("复制记录")]));
    cx.redraw();
    cx.need(Role::List, "复制记录");
}

#[gpui::test]
fn a_shortcut_on_a_row_button_is_not_bound(cx: &mut TestAppContext) {
    let mut page_button = button("刷新").on("refresh");
    page_button.shortcut = "Ctrl+R".into();
    let mut row_button = button("删掉").on("remove");
    row_button.shortcut = "Ctrl+D".into();
    let row = row_item("a", "第一条").button(row_button);
    let (_, told, cx) = show(cx, column([Node::from(page_button), fuyu_view::List::of("history", [row]).into()]));
    cx.keys("ctrl-d");
    assert!(told.take().is_empty());
    cx.keys("ctrl-r");
    assert_eq!(told.take(), [json!({ "action": "\"refresh\"" })]);
}

#[gpui::test]
fn picking_many_and_dragging_by_key_reach_the_plugin(cx: &mut TestAppContext) {
    let rows = [row_item("a", "第一条"), row_item("b", "第二条")];
    let made = fuyu_view::List::of("history", rows).selection(fuyu_view::Selection::Multi, "pick").sorts("sort");
    let (_, told, cx) = show(cx, column([made]));
    cx.keys("tab ctrl-a");
    assert_eq!(told.take(), [json!({ "action": "\"pick\"", "list": "history", "value": ["a", "b"] })]);
    cx.keys("escape down alt-up");
    assert!(told.take().contains(&json!({ "action": "\"sort\"", "list": "history", "row": "b", "value": "a" })));
}
