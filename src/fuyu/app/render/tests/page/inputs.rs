use fuyu_api::Edit;
use fuyu_view::{Input, Node, SendWhen, column, input, text};
use gpui::{Entity, Role, TestAppContext, VisualTestContext};

use app_render::Page;

use crate::support::{Seen, act, set, show};

fn title() -> Input {
    input("title", "标题").on("typed")
}

fn held(page: &Entity<Page>, cx: &mut VisualTestContext, key: &str) -> String {
    cx.update(|_, cx| page.read(cx).input(key).expect("the input is kept").read(cx).text(cx).to_string())
}

fn edit(page: &Entity<Page>, cx: &mut VisualTestContext, key: &str, edit: Edit) -> bool {
    let done = cx.update(|window, cx| page.update(cx, |page, cx| page.edit(key, edit, window, cx)));
    cx.run_until_parked();
    done
}

#[gpui::test]
fn typed_words_survive_a_new_tree(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([title().value("初值")]));
    assert_eq!(held(&page, cx, "title"), "初值");
    cx.press(Role::TextInput, "标题");
    cx.simulate_input("abc");
    let typed = held(&page, cx, "title");
    assert!(typed.contains("abc"), "{typed}");
    set(&page, cx, column([Node::from(text("上面多了一行")), title().value("别的初值").on("again").into()]));
    assert_eq!(held(&page, cx, "title"), typed);
    cx.wait(400);
    assert_eq!(told.take(), [act("again", typed)]);
}

#[gpui::test]
fn an_input_the_tree_dropped_is_let_go(cx: &mut TestAppContext) {
    let (page, _, cx) = show(cx, column([title().value("一")]));
    let weak = cx.update(|_, cx| page.read(cx).input("title").expect("the input is kept").downgrade());
    set(&page, cx, column([text("没有框了")]));
    cx.redraw();
    assert!(cx.update(|_, cx| page.read(cx).input("title").is_none()));
    assert!(cx.node(Role::TextInput, "标题").is_none());
    assert!(weak.upgrade().is_none());
    set(&page, cx, column([title().value("二")]));
    assert_eq!(held(&page, cx, "title"), "二");
}

#[gpui::test]
fn enter_goes_to_submit_and_does_not_repeat_what_was_sent(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([title().submit("add"), input("search", "搜索").on("find")]));
    cx.press(Role::TextInput, "标题");
    cx.simulate_input("ab");
    cx.keys("enter");
    assert_eq!(told.take(), [act("add", "ab")]);
    cx.press(Role::TextInput, "搜索");
    cx.wait(400);
    told.take();
    cx.simulate_input("cd");
    cx.wait(400);
    assert_eq!(told.take(), [act("find", "cd")]);
    cx.keys("enter");
    assert!(told.take().is_empty());
    cx.simulate_input("e");
    cx.keys("enter");
    assert_eq!(told.take(), [act("find", "cde")]);
}

#[gpui::test]
fn a_plugin_edits_the_box_by_its_key(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([title().value("旧"), input("note", "备注").send(SendWhen::Enter).on("noted")]));
    assert!(edit(&page, cx, "title", Edit::Set("新".into())));
    assert_eq!(held(&page, cx, "title"), "新");
    assert_eq!(held(&page, cx, "note"), "");
    cx.wait(400);
    assert!(told.take().is_empty());
    assert!(edit(&page, cx, "title", Edit::Insert("字".into())));
    assert!(held(&page, cx, "title").contains('字') && held(&page, cx, "title").contains('新'));
    assert!(edit(&page, cx, "title", Edit::Clear));
    assert_eq!(held(&page, cx, "title"), "");
    assert!(!edit(&page, cx, "missing", Edit::Clear));
}

#[gpui::test]
fn the_same_words_are_sent_again_after_the_plugin_cleared_the_box(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([title()]));
    cx.press(Role::TextInput, "标题");
    cx.simulate_input("ab");
    cx.wait(400);
    assert_eq!(told.take(), [act("typed", "ab")]);
    assert!(edit(&page, cx, "title", Edit::Clear));
    cx.simulate_input("ab");
    cx.keys("enter");
    assert_eq!(told.take(), [act("typed", "ab")]);
}
