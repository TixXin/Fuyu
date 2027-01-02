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

struct Later {
    page: gpui::Entity<app_render::Page>,
    shows: bool,
}

impl gpui::Render for Later {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};
        gpui::div().size_full().children(self.shows.then(|| self.page.clone()))
    }
}

#[gpui::test]
fn a_box_that_came_before_its_page_was_shown_still_gets_the_keyboard(cx: &mut TestAppContext) {
    use gpui::AppContext;
    let (root, cx) = cx.add_window_view(|_, cx| {
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        Later { page: cx.new(|_| app_render::Page::new(|_| {})), shows: false }
    });
    cx.simulate_accessibility_activation();
    let page = cx.update(|_, cx| root.read(cx).page.clone());
    let boxes = column([input("note", "备注"), input("search", "搜索").autofocus()]);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.set(boxes.into(), window, cx);
            page.focus_box_once_drawn(cx);
        });
    });
    for _ in 0..3 {
        cx.run_until_parked();
        cx.redraw();
    }
    cx.update(|window, cx| window.blur(cx));
    cx.update(|_, cx| root.update(cx, |root, cx| {
        root.shows = true;
        cx.notify();
    }));
    cx.redraw();
    cx.redraw();
    let held = cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().expect("a tree");
        tree.nodes.iter().find(|(id, _)| *id == tree.focus).and_then(|(_, node)| node.label().map(str::to_owned))
    });
    assert_eq!(held.as_deref(), Some("搜索"));
}

#[gpui::test]
fn only_the_first_visible_editor_gets_autofocus_in_tree_order(cx: &mut TestAppContext) {
    use fuyu_view::{button, popover, textarea};
    let boxes = column([
        Node::from(popover("详情", button("展开"), input("hidden", "隐藏").autofocus())),
        textarea("first", "正文").autofocus().into(),
        input("last", "标题").autofocus().into(),
    ]);
    let (page, _, cx) = show(cx, boxes);
    let focused = |cx: &mut VisualTestContext| {
        cx.redraw();
        cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("a tree");
            tree.nodes.iter().find(|(id, _)| *id == tree.focus).and_then(|(_, node)| node.label().map(str::to_owned))
        })
    };
    assert_eq!(focused(cx).as_deref(), Some("正文"));
    cx.press(Role::TextInput, "标题");
    assert_eq!(focused(cx).as_deref(), Some("标题"));
    cx.update(|_, cx| page.update(cx, |page, cx| page.focus_box_once_drawn(cx)));
    cx.run_until_parked();
    assert_eq!(focused(cx).as_deref(), Some("正文"));
}

#[gpui::test]
fn time_and_number_inputs_hand_over_tidied_values_before_a_button(cx: &mut TestAppContext) {
    use fuyu_view::{InputKind, button};
    use serde_json::json;

    let tree = column([
        Node::from(input("at", "时间").kind(InputKind::Time).value("8:00").on("at")),
        input("count", "数量").kind(InputKind::Number).value("1.0").on("count").into(),
        button("保存").shortcut("Ctrl+Enter").on("save").into(),
    ]);
    let (_, told, cx) = show(cx, tree);

    cx.press(Role::Button, "保存");
    assert_eq!(told.take(), [json!({ "action": "\"save\"" })]);
    cx.wait(250);

    cx.press(Role::TextInput, "时间");
    cx.keys("secondary-a");
    cx.simulate_input("9:30");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("at", "09:30"), json!({ "action": "\"save\"" })]);
    cx.keys("secondary-a");
    cx.simulate_input("8:00");
    assert_eq!(told.take(), [act("at", "08:00")]);
    cx.wait(500);
    assert!(told.take().is_empty());

    cx.keys("secondary-a");
    cx.simulate_input("9:30");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("at", "09:30"), json!({ "action": "\"save\"" })]);
    cx.wait(500);
    assert!(told.take().is_empty());

    cx.keys("secondary-a");
    cx.simulate_input("930");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [json!({ "action": "\"save\"" })]);
    cx.wait(250);

    cx.keys("secondary-a");
    cx.simulate_input("09：45");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("at", "09:45"), json!({ "action": "\"save\"" })]);
    cx.wait(500);
    assert!(told.take().is_empty());

    cx.press(Role::TextInput, "数量");
    cx.keys("secondary-a");
    cx.simulate_input("１２");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("count", "12"), json!({ "action": "\"save\"" })]);
    cx.wait(500);
    assert!(told.take().is_empty());

    cx.keys("secondary-a");
    cx.simulate_input("1.50");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("count", "1.5"), json!({ "action": "\"save\"" })]);
    cx.wait(500);
    assert!(told.take().is_empty());
}

#[gpui::test]
fn backspacing_an_inserted_edit_back_to_the_sent_value_does_not_resend_on_button_press(cx: &mut TestAppContext) {
    use fuyu_view::button;
    use serde_json::json;

    let tree = column([Node::from(title()), button("保存").shortcut("Ctrl+Enter").on("save").into()]);
    let (page, told, cx) = show(cx, tree);
    cx.press(Role::TextInput, "标题");
    cx.simulate_input("hello");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [act("typed", "hello"), json!({ "action": "\"save\"" })]);
    cx.wait(250);

    assert!(edit(&page, cx, "title", Edit::Insert("!".into())));
    cx.keys("end backspace");
    assert_eq!(held(&page, cx, "title"), "hello");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [json!({ "action": "\"save\"" })]);
    cx.keys("secondary-a backspace");
    assert_eq!(told.take(), [act("typed", "")]);
    cx.wait(500);
    assert!(told.take().is_empty());
}
