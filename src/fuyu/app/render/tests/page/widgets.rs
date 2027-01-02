use std::{cell::RefCell, rc::Rc, time::Duration};

use app_kit::image::{Decoded, Frame, Wanted, serve_pictures};
use app_render::Page;
use fuyu_view::{
    Control, Field, Icon, IconSource, List, Node, Row, Section, Selection, button, column, form, image, input, list, menu, menu_item, popover, row_item, text, toast,
};
use gpui::{Entity, Modifiers, MouseButton, Role, Task, TestAppContext, VisualTestContext, point, px};
use serde_json::json;

use crate::support::{Seen, act, set, show};

mod menu;

fn middle(cx: &mut VisualTestContext, role: Role, label: &str) -> gpui::Point<gpui::Pixels> {
    let bounds = cx.need(role, label).bounds().expect("a drawn node has bounds");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    point(px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32), px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32))
}

fn right_click(cx: &mut VisualTestContext, role: Role, label: &str) {
    let at = middle(cx, role, label);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.run_until_parked();
}

pub(crate) fn pictures(cx: &mut VisualTestContext) -> Rc<RefCell<Vec<String>>> {
    let asked = Rc::<RefCell<Vec<String>>>::default();
    let keys = Rc::clone(&asked);
    cx.update(|_, cx| {
        let load = Rc::new(move |wanted: Wanted, _: &mut gpui::App| {
            keys.borrow_mut().push(wanted.key.to_string());
            let frame = Frame { width: 2, height: 2, bgra: vec![255; 16], delay: Duration::ZERO };
            Task::ready(Ok(Decoded { width: 2, height: 2, frames: vec![frame] }))
        });
        serve_pictures(load, 1 << 20, cx);
    });
    cx.redraw();
    cx.redraw();
    asked
}

#[gpui::test]
fn a_picture_is_loaded_from_the_plugin_and_can_be_pressed(cx: &mut TestAppContext) {
    let tree = column([
        Node::from(image("art/a.png", "封面").width(80).on("cover")),
        image("art/b.png", "插图").width(40).into(),
        List::of("l", [row_item("r", "行").lead(image("art/c.png", "缩略图").width(32).on("thumb"))]).into(),
    ]);
    let (_, told, cx) = show(cx, tree);
    let asked = pictures(cx);
    let asked = asked.borrow();
    for key in ["plug/art/a.png", "plug/art/b.png", "plug/art/c.png"] {
        assert!(asked.iter().any(|one| one == key), "{asked:?}");
    }
    cx.need(Role::Image, "插图");
    cx.press(Role::Button, "封面");
    assert_eq!(told.take(), [json!({ "action": "\"cover\"" })]);
    cx.press(Role::Button, "缩略图");
    assert_eq!(told.take(), [json!({ "action": "\"thumb\"", "list": "l", "row": "r" })]);
}

#[gpui::test]
fn a_picture_can_stand_in_every_icon_slot(cx: &mut TestAppContext) {
    let of = |path: &str| IconSource::Asset(path.into());
    let tree = column([
        Node::from(Icon::of(of("blob:1"))),
        button("放").icon_of(of("data:thumbs/b.png")).into(),
        menu("更多", [menu_item("a", "甲")]).icon_of(of("art/c.webp")).into(),
        List::of("l", [row_item("r", "行").lead(Icon::of(of("blob:4")))]).into(),
        Icon::of(of("art/line.svg")).into(),
    ]);
    let (_, _, cx) = show(cx, tree);
    let asked = pictures(cx);
    let mut asked = asked.borrow().clone();
    asked.sort();
    assert_eq!(asked, ["plug/art/c.webp", "plug/blob:1", "plug/blob:4", "plug/data:thumbs/b.png"]);
}

#[gpui::test]
fn a_menu_button_hands_back_the_action_of_the_item(cx: &mut TestAppContext) {
    let made = menu("操作", [menu_item("wrap", "换行").checked(false).stays().on("wrap"), menu_item("off", "停用的").disabled(true).on("off")])
        .group("别的", [menu_item("more", "更多项").inside("", [menu_item("about", "关于").on("about")])]);
    let (_, told, cx) = show(cx, column([made]));
    cx.press(Role::Button, "操作");
    cx.press(Role::MenuItemCheckBox, "换行");
    assert_eq!(told.take(), [act("wrap", true)]);
    cx.press(Role::MenuItemCheckBox, "换行");
    assert_eq!(told.take(), [act("wrap", false)]);
    cx.press(Role::MenuItem, "停用的");
    assert!(told.take().is_empty());
    cx.press(Role::MenuItem, "更多项");
    cx.press(Role::MenuItem, "关于");
    assert_eq!(told.take(), [json!({ "action": "\"about\"" })]);
    assert!(cx.node(Role::MenuItem, "关于").is_none());
}

fn with_menu(id: &str, title: &str) -> Row {
    row_item(id, title).menu(menu("", [menu_item("pin", "置顶").shortcut("Delete").on("pin"), menu_item("rename", "重命名").renames()]))
}

fn files() -> List {
    List::of("files", [with_menu("a", "第一条"), with_menu("b", "第二条")]).selection(Selection::Multi, "pick").renames("renamed").peeks("peek")
}

#[gpui::test]
fn a_cell_of_a_grid_is_renamed_from_its_menu(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([files().grid(fuyu_view::Columns::Count(2))]));
    right_click(cx, Role::GridCell, "第二条");
    cx.press(Role::MenuItem, "重命名");
    cx.redraw();
    cx.simulate_input("新名字");
    cx.keys("enter");
    assert_eq!(told.take(), [json!({ "action": "\"renamed\"", "list": "files", "row": "b", "value": "新名字" })]);
}

#[gpui::test]
fn a_row_menu_tells_which_rows_and_which_item(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([files()]));
    let pin = |rows: &[&str]| json!({ "action": "\"pin\"", "list": "files", "row": rows[0], "value": rows });
    right_click(cx, Role::ListItem, "第二条");
    cx.press(Role::MenuItem, "置顶");
    assert_eq!(told.take(), [pin(&["b"])]);
    cx.keys("secondary-a");
    told.take();
    cx.keys("shift-f10");
    cx.press(Role::MenuItem, "置顶");
    assert_eq!(told.take(), [pin(&["a", "b"])]);
    cx.keys("delete");
    assert_eq!(told.take(), [pin(&["a", "b"])]);
}

#[gpui::test]
fn a_row_is_renamed_from_its_menu_or_by_key_and_looked_at(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([files()]));
    let renamed = |row: &str, name: &str| json!({ "action": "\"renamed\"", "list": "files", "row": row, "value": name });
    right_click(cx, Role::ListItem, "第二条");
    cx.press(Role::MenuItem, "重命名");
    cx.redraw();
    cx.simulate_input("新名字");
    cx.keys("enter");
    assert_eq!(told.take(), [renamed("b", "新名字")]);
    cx.keys("f2");
    cx.redraw();
    cx.simulate_input("又一个");
    cx.keys("enter");
    assert_eq!(told.take(), [renamed("b", "又一个")]);
    let space = gpui::Keystroke::parse("space").expect("a key");
    cx.update(|window, cx| window.dispatch_keystroke(space.clone(), cx));
    cx.wait(600);
    cx.simulate_event(gpui::KeyUpEvent { keystroke: space });
    cx.run_until_parked();
    let look = |on: bool| json!({ "action": "\"peek\"", "list": "files", "row": "b", "value": on });
    assert_eq!(told.take(), [look(true), look(false)]);
}

fn put(page: &Entity<Page>, cx: &mut VisualTestContext, id: &str, rows: Vec<Row>) {
    assert!(cx.update(|window, cx| page.update(cx, |page, cx| page.put_rows(id, 0, rows, window, cx))));
    cx.run_until_parked();
    cx.redraw();
}

#[gpui::test]
fn rows_that_arrive_later_bring_their_menus(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([list("history", 2)]));
    put(&page, cx, "history", vec![with_menu("a", "第一条"), with_menu("b", "第二条")]);
    told.take();
    right_click(cx, Role::ListItem, "第一条");
    cx.press(Role::MenuItem, "置顶");
    assert_eq!(told.take(), [json!({ "action": "\"pin\"", "list": "history", "row": "a", "value": ["a"] })]);
    right_click(cx, Role::ListItem, "第二条");
    put(&page, cx, "history", vec![with_menu("c", "第三条"), with_menu("a", "第一条")]);
    cx.press(Role::MenuItem, "置顶");
    assert!(told.take().is_empty());
    set(&page, cx, column([list("history", 2)]));
    put(&page, cx, "history", vec![with_menu("b", "第二条"), with_menu("a", "第一条")]);
    assert!(told.take().iter().all(|event| event.get("rows").is_some()));
    right_click(cx, Role::ListItem, "第二条");
    cx.press(Role::MenuItem, "置顶");
    assert_eq!(told.take(), [json!({ "action": "\"pin\"", "list": "history", "row": "b", "value": ["b"] })]);
}

fn card() -> fuyu_view::Popover {
    let fields = form([Section::new(vec![Field::new("sound", "响一声", Control::Toggle(false))])]).on("changed");
    let inside = column([Node::from(text("里面的字")), button("里面的按钮").on("inside").into(), fields.into(), input("note", "备注").on("note").into()]);
    popover("详情", button("看详情"), inside)
}

#[gpui::test]
fn a_popover_opens_on_its_trigger_and_what_is_inside_works(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([card()]));
    assert!(cx.node(Role::Button, "里面的按钮").is_none());
    cx.press(Role::Button, "看详情");
    cx.need(Role::Dialog, "详情");
    cx.press(Role::Button, "里面的按钮");
    assert_eq!(told.take(), [json!({ "action": "\"inside\"" })]);
    cx.press(Role::Switch, "响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": true })]);
    set(&page, cx, column([card()]));
    cx.need(Role::Dialog, "详情");
    cx.need(Role::Switch, "响一声");
    cx.need(Role::TextInput, "备注");
    cx.keys("escape");
    assert!(cx.node(Role::Dialog, "详情").is_none());
}

#[gpui::test]
fn a_popover_in_a_row_keeps_the_row(cx: &mut TestAppContext) {
    let inner = popover("更多信息", button("展开看"), button("删它").on("drop"));
    let (_, told, cx) = show(cx, column([List::of("l", [row_item("r", "行").trail(inner)])]));
    cx.press(Role::Button, "展开看");
    cx.press(Role::Button, "删它");
    assert_eq!(told.take(), [json!({ "action": "\"drop\"", "list": "l", "row": "r" })]);
}

fn page_with(toasted: Option<&str>) -> Node {
    let mut page = column([text("内容")]);
    if let Some(id) = toasted {
        page = page.push(toast(id, format!("删掉了 {id}")).undo("undo").gone("gone").seconds(6));
    }
    page.into()
}

#[gpui::test]
fn a_toast_answers_undo_once_and_does_not_come_back(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, page_with(Some("one")));
    cx.need(Role::Status, "删掉了 one");
    cx.press(Role::Button, "撤销");
    assert_eq!(told.take(), [act("undo", "one")]);
    set(&page, cx, page_with(Some("one")));
    assert!(cx.node(Role::Status, "删掉了 one").is_none());
    set(&page, cx, page_with(None));
    set(&page, cx, page_with(Some("one")));
    cx.need(Role::Status, "删掉了 one");
}

#[gpui::test]
fn a_toast_goes_after_its_seconds_and_is_withdrawn_with_its_node(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, page_with(Some("one")));
    cx.wait(5_000);
    set(&page, cx, page_with(Some("one")));
    assert!(told.take().is_empty());
    cx.wait(2_000);
    assert_eq!(told.take(), [act("gone", "one")]);
    set(&page, cx, page_with(Some("two")));
    cx.need(Role::Status, "删掉了 two");
    set(&page, cx, page_with(None));
    assert!(cx.node(Role::Status, "删掉了 two").is_none());
    cx.wait(10_000);
    assert!(told.take().is_empty());
}

#[gpui::test]
fn a_menu_names_the_keys_that_press_its_items(cx: &mut TestAppContext) {
    let row = row_item("a", "第一条").menu(menu("", [menu_item("edit", "编辑").shortcut("Ctrl+E").on("edit")]));
    let (_, told, cx) = show(cx, column([List::of("files", [row])]));
    right_click(cx, Role::ListItem, "第一条");
    let item = cx.node(Role::MenuItem, "编辑").expect("the menu is open");
    assert_eq!(item.keyboard_shortcut(), Some(if cfg!(target_os = "macos") { "⌘E" } else { "Ctrl+E" }));
    cx.keys("secondary-e");
    assert_eq!(told.take(), [json!({ "action": "\"edit\"", "list": "files", "row": "a", "value": ["a"] })]);
}

#[gpui::test]
fn a_popover_beside_an_input_opens_and_works(cx: &mut TestAppContext) {
    let inner = popover("筛选", button("怎么筛"), column([Node::from(button("只看图片").on("images")), popover("更多筛选", button("再细一点"), button("按大小").on("size")).into()]));
    let tree = Node::from(input("find", "搜索").on("find").before(inner).after(popover("帮助", button("怎么搜"), text("用空格分开"))));
    assert_eq!(fuyu_view::check(&tree), Ok(()));
    let (_, told, cx) = show(cx, tree);
    cx.press(Role::Button, "怎么筛");
    cx.press(Role::Button, "只看图片");
    assert_eq!(told.take(), [json!({ "action": "\"images\"" })]);
    cx.press(Role::Button, "再细一点");
    cx.press(Role::Button, "按大小");
    assert_eq!(told.take(), [json!({ "action": "\"size\"" })]);
    cx.keys("escape escape");
    cx.press(Role::Button, "怎么搜");
    cx.need(Role::Label, "用空格分开");
}

#[gpui::test]
fn input_slots_inside_a_popover_survive_stateful_list_row_updates(cx: &mut TestAppContext) {
    let search = input("find", "搜索").on("find").before(button("筛选").on("filter")).after(button("清空").on("clear"));
    let tree = column([
        Node::from(popover("搜索框", button("打开搜索"), search)),
        list("items", 2).into(),
    ]);
    let (page, told, cx) = show(cx, tree);
    told.take();
    cx.press(Role::Button, "打开搜索");
    cx.need(Role::Button, "筛选");
    cx.need(Role::Button, "清空");

    put(&page, cx, "items", vec![row_item("a", "第一条").lead(fuyu_view::toggle("启用", false).on("toggle"))]);
    assert!(told.take().iter().all(|event| event.get("rows").is_some()));
    cx.press(Role::Button, "筛选");
    assert_eq!(told.take(), [json!({ "action": "\"filter\"" })]);
    cx.press(Role::Button, "清空");
    assert_eq!(told.take(), [json!({ "action": "\"clear\"" })]);
}
