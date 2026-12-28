use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

use app_render::Page;
use fuyu_view::{ChartKind, Columns, List, Node, Row, SendWhen, button, chart, column, input, list, row_item, series, text, toggle};
use gpui::{Entity, Modifiers, MouseButton, Role, Task, TestAppContext, VisualTestContext, point, px};
use serde_json::json;

use crate::support::{Seen, act, set, show};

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
fn pages_retry_errors_but_do_not_poll_an_empty_result(cx: &mut TestAppContext) {
    for made in [list("items", 3), list("items", 3).grid(Columns::Count(2))] {
        let (page, told, cx) = show(cx, made);
        let need = [json!({ "rows": "items", "from": 0, "to": 3 })];
        assert_eq!(told.take(), need);
        cx.update(|_, cx| page.update(cx, |page, cx| page.rows_failed("items", 0, cx)));
        cx.redraw();
        assert_eq!(told.take(), need);
        assert!(put(&page, cx, "items", 0, Vec::new()));
        cx.redraw();
        assert!(told.take().is_empty());
    }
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
fn a_page_of_rows_cannot_take_another_rows_id_or_an_input_elsewhere(cx: &mut TestAppContext) {
    let mut first = list("a", 120);
    first.rows.push(row_item("inline", "内置行"));
    let tree = column([Node::from(input("search", "搜索")), first.into(), list("b", 120).into()]);
    let (page, _, cx) = show(cx, tree);
    let reply = |id: &str, key: &str| row_item(id, id).extra(input(key, "回复"));
    assert!(!put(&page, cx, "a", 40, vec![reply("inline", "new")]));
    assert!(put(&page, cx, "a", 0, vec![reply("one", "edit")]));
    assert!(put(&page, cx, "b", 0, vec![reply("one", "other")]));
    assert!(!put(&page, cx, "a", 40, vec![reply("one", "new")]));
    assert!(!put(&page, cx, "a", 40, vec![reply("two", "edit")]));
    assert!(!put(&page, cx, "a", 40, vec![reply("two", "other")]));
    assert!(!put(&page, cx, "a", 40, vec![reply("two", "search")]));
    assert!(!put(&page, cx, "a", 40, vec![reply("two", "b")]));
    let nested = fuyu_view::popover("详情", button("看"), fuyu_view::textarea("edit", "备注"));
    assert!(!put(&page, cx, "a", 40, vec![reply("two", "new"), row_item("three", "三").extra(nested)]));
    assert!(cx.update(|_, cx| page.read(cx).input("new").is_none()));
    assert!(put(&page, cx, "a", 40, vec![reply("two", "new")]));
    assert!(put(&page, cx, "a", 40, vec![reply("three", "third")]));
    assert!(put(&page, cx, "a", 80, vec![reply("two", "new")]));
}

#[gpui::test]
fn replacements_can_reorder_rows_but_cannot_inherit_a_different_owners_text(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([list("a", 80)]));
    let first = || row_item("one", "一").extra(input("answer", "回复").value("行内").on("reply"));
    let second = || row_item("two", "二");
    assert!(put(&page, cx, "a", 0, vec![first(), second()]));
    assert!(put(&page, cx, "a", 0, vec![second(), first()]));
    assert!(!put(&page, cx, "a", 40, vec![first()]));
    assert!(!put(&page, cx, "a", 40, vec![second()]));
    cx.press(Role::TextInput, "回复");
    cx.simulate_input("草稿");
    set(&page, cx, column([Node::from(input("answer", "搜索").value("页内").on("search")), list("a", 80).into()]));
    let current = cx.update(|_, cx| page.read(cx).input("answer").unwrap());
    assert_eq!(cx.update(|_, cx| current.read(cx).text(cx).to_string()), "页内");
    assert!(!put(&page, cx, "a", 0, vec![first()]));
    told.take();
    cx.press(Role::TextInput, "搜索");
    cx.simulate_input("词");
    cx.wait(400);
    assert!(told.take().iter().any(|event| event["action"] == "\"search\"" && event.get("row").is_none()));
}

#[gpui::test]
fn paged_rows_need_titles_when_the_list_allows_selection(cx: &mut TestAppContext) {
    let made = list("a", 80).selection(fuyu_view::Selection::Multi, "pick");
    let (page, _, cx) = show(cx, column([made]));
    assert!(!put(&page, cx, "a", 0, vec![row_item("one", "　 ")]));
    assert!(put(&page, cx, "a", 0, vec![row_item("one", "第一行")]));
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
    cx.keys("secondary-d");
    assert!(told.take().is_empty());
    cx.keys("secondary-r");
    assert_eq!(told.take(), [json!({ "action": "\"refresh\"" })]);
}

#[gpui::test]
fn picking_many_and_dragging_by_key_reach_the_plugin(cx: &mut TestAppContext) {
    let rows = [row_item("a", "第一条"), row_item("b", "第二条")];
    let made = fuyu_view::List::of("history", rows).selection(fuyu_view::Selection::Multi, "pick").sorts("sort");
    let (_, told, cx) = show(cx, column([made]));
    cx.keys("tab secondary-a");
    assert_eq!(told.take(), [json!({ "action": "\"pick\"", "list": "history", "value": ["a", "b"] })]);
    cx.keys("escape down alt-up");
    assert!(told.take().contains(&json!({ "action": "\"sort\"", "list": "history", "row": "b", "value": "a" })));
}

fn drags(cx: &mut VisualTestContext, label: &str) -> bool {
    let from = cx.middle(Role::ListItem, label);
    let (to, none) = (from + point(px(0.0), px(8.0)), Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, none);
    cx.simulate_mouse_move(to, MouseButton::Left, none);
    let dragging = cx.update(|_, cx| cx.has_active_drag());
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    cx.run_until_parked();
    cx.wait(400);
    cx.redraw();
    dragging
}

#[gpui::test]
fn rows_can_be_dragged_out_once_one_of_them_has_files(cx: &mut TestAppContext) {
    let file = std::env::temp_dir().join("shot.png").to_string_lossy().into_owned();
    let shots = |files: &[&String]| column([List::of("shots", [row_item("a", "甲").files(files.iter().copied())])]);
    let (page, _, cx) = show(cx, shots(&[]));
    assert!(!drags(cx, "甲"));
    set(&page, cx, shots(&[&file]));
    assert!(drags(cx, "甲"));
    set(&page, cx, shots(&[]));
    assert!(!drags(cx, "甲"));
    set(&page, cx, column([list("history", 1)]));
    assert!(put(&page, cx, "history", 0, vec![row_item("b", "乙")]));
    assert!(!drags(cx, "乙"));
    assert!(put(&page, cx, "history", 0, vec![row_item("b", "乙").files([&file])]));
    assert!(drags(cx, "乙"));
    assert!(put(&page, cx, "history", 0, vec![row_item("c", "丙")]));
    assert!(!drags(cx, "丙"));
}

#[gpui::test]
fn a_search_box_drives_the_list_that_names_it(cx: &mut TestAppContext) {
    let search = || Node::from(input("search", "搜索").send(SendWhen::Every).on("find"));
    let history = || List::of("history", numbered(0, 3));
    let driven = || column([Node::from(history().keys_from("search")), search()]);
    let open = |row: u32| json!({ "action": format!("\"open {row}\""), "list": "history", "row": format!("r{row}") });
    let (page, told, cx) = show(cx, driven());
    cx.press(Role::TextInput, "搜索");
    cx.keys("down enter");
    assert_eq!(told.take(), [open(1)]);
    cx.keys("a");
    assert_eq!(told.take(), [act("find", "a")]);
    cx.keys("enter");
    assert!(told.take().is_empty());
    set(&page, cx, driven());
    cx.keys("enter down enter");
    assert_eq!(told.take(), [open(0), open(1)]);

    set(&page, cx, column([Node::from(history()), search()]));
    cx.keys("up enter");
    assert!(told.take().is_empty());
    set(&page, cx, driven());
    cx.keys("enter");
    assert_eq!(told.take().len(), 1);

    let weak = cx.update(|_, cx| page.read(cx).list("history").expect("the list is kept").downgrade());
    set(&page, cx, column([search()]));
    cx.redraw();
    assert!(weak.upgrade().is_none());
    cx.keys("down enter");
    assert!(told.take().is_empty());

    set(&page, cx, column([Node::from(history().keys_from("search"))]));
    set(&page, cx, driven());
    cx.press(Role::TextInput, "搜索");
    told.take();
    cx.keys("down enter");
    assert_eq!(told.take(), [open(1)]);
}

#[gpui::test]
fn rows_dragged_to_another_program_are_told_only_when_they_landed(cx: &mut TestAppContext) {
    let here = std::env::current_dir().expect("a folder").to_string_lossy().into_owned();
    let files = || List::of("shelf", [row_item("a", "甲").files([here.clone()]), row_item("b", "乙")]).name("文件").on_dragged("gone");
    for (tree, role) in [(files(), Role::ListItem), (files().grid(Columns::Count(2)), Role::GridCell)] {
        let (_, told, cx) = show(cx, tree);
        let landed = Rc::new(Cell::new(true));
        let answer = Rc::clone(&landed);
        cx.update(|window, cx| {
            app_kit::DragOut::install(move |_, _| answer.get(), cx);
            window.refresh();
        });
        let carry = |cx: &mut VisualTestContext| {
            let from = cx.middle(role, "甲");
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(from + point(px(20.0), px(0.0)), MouseButton::Left, Modifiers::default());
            assert!(!cx.update(|_, cx| app_kit::DragOut::is_on(cx)));
            cx.simulate_mouse_move(point(px(-30.0), px(-30.0)), MouseButton::Left, Modifiers::default());
            assert!(cx.update(|_, cx| app_kit::DragOut::is_on(cx)));
            cx.simulate_event(gpui::FileDropEvent::Ended);
            assert!(!cx.update(|_, cx| app_kit::DragOut::is_on(cx)));
            cx.simulate_mouse_up(point(px(-30.0), px(-30.0)), MouseButton::Left, Modifiers::default());
        };
        carry(cx);
        assert_eq!(told.take(), [json!({ "action": "\"gone\"", "list": "shelf", "value": ["a"] })]);
        landed.set(false);
        carry(cx);
        assert!(told.take().is_empty());
    }
}

#[gpui::test]
fn a_drag_the_system_carries_is_told_only_when_another_program_took_the_files(cx: &mut TestAppContext) {
    let here = std::env::current_dir().expect("a folder");
    let tree = List::of("shelf", [row_item("a", "甲").files([here.to_string_lossy().into_owned()])]).name("文件").on_dragged("gone");
    let (_, told, cx) = show(cx, tree);
    let taken = Rc::new(Cell::new(false));
    let carried = Rc::new(RefCell::new(Vec::<PathBuf>::new()));
    cx.update(|window, cx| {
        let (taken, carried) = (Rc::clone(&taken), Rc::clone(&carried));
        app_kit::DragOut::drive(
            move |files, _, _| {
                carried.borrow_mut().extend(files);
                Some(Task::ready(taken.get()))
            },
            cx,
        );
        window.refresh();
    });
    for landed in [false, true] {
        taken.set(landed);
        let from = cx.middle(Role::ListItem, "甲");
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + point(px(20.0), px(0.0)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(point(px(-30.0), px(-30.0)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(point(px(-30.0), px(-30.0)), MouseButton::Left, Modifiers::default());
        assert!(!cx.update(|_, cx| app_kit::DragOut::is_on(cx)));
        assert_eq!(carried.take(), std::slice::from_ref(&here));
        let expected = if landed { vec![json!({ "action": "\"gone\"", "list": "shelf", "value": ["a"] })] } else { Vec::new() };
        assert_eq!(told.take(), expected);
    }
}

#[gpui::test]
fn a_chart_at_the_end_of_a_row_leaves_the_words_beside_it_on_one_line(cx: &mut TestAppContext) {
    let spark = chart("走势图", ChartKind::Spark).series(series("价", [1.0, 3.0, 2.0])).height(20);
    let rows = [row_item("a", "上证指数").meta(text("SH 000001")).trail(spark).trail(text("3557.74")).trail(text("-0.72%"))];
    let (_, _, cx) = show(cx, column([List::of("watch", rows)]));
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let drawn = cx.need(Role::Image, "走势图：最新 2，最低 1，最高 3").bounds().expect("a drawn chart has bounds");
    let wide = (drawn.x1 - drawn.x0) / scale;
    assert!(wide > 20.0 && wide <= 64.0, "{wide}");
    let row = cx.need(Role::ListItem, "上证指数").bounds().expect("a drawn row has bounds");
    let tall = (row.y1 - row.y0) / scale;
    assert!(tall < 70.0, "{tall}");
}
