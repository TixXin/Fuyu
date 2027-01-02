use app_render::{Event, Page};
use fuyu_api::Edit;
use fuyu_view::{Control, DiffRow, Field, List, Node, Section, SendWhen, button, code, column, diff, diff_rows, form, markdown, row_item, textarea, viewer};
use gpui::{ClipboardItem, Entity, Image, ImageFormat, Modifiers, Role, TestAppContext, VisualTestContext, point, px};
use serde_json::json;

use crate::support::{Seen, act, secondary_alt, set, show};

mod purpose;

fn type_in(cx: &mut VisualTestContext, name: &str, words: &str) {
    cx.press(Role::MultilineTextInput, name);
    cx.simulate_input(words);
}

fn edit(page: &Entity<Page>, cx: &mut VisualTestContext, key: &str, edit: Edit) -> bool {
    let made = cx.update(|window, cx| page.update(cx, |page, cx| page.edit(key, edit, window, cx)));
    cx.run_until_parked();
    made
}

fn words(value: &str) -> serde_json::Value {
    act("words", value)
}

#[gpui::test]
fn words_in_a_text_area_reach_the_plugin_before_a_button_clicked_at_once(cx: &mut TestAppContext) {
    let tree = column([Node::from(textarea("note", "备注").on("words")), button("保存").on("save").into()]);
    let (_, told, cx) = show(cx, tree);
    type_in(cx, "备注", "第一句");
    assert!(told.take().is_empty());
    cx.press(Role::Button, "保存");
    assert_eq!(told.take(), [words("第一句"), json!({ "action": "\"save\"" })]);
    cx.wait(1_000);
    assert!(told.take().is_empty());
    type_in(cx, "备注", "！");
    cx.wait(1_000);
    assert_eq!(told.take(), [words("第一句！")]);
}

#[gpui::test]
fn a_text_area_can_hand_over_as_it_is_typed_and_still_submit_on_enter(cx: &mut TestAppContext) {
    let area = textarea("say", "原文").send(SendWhen::Every).enter_submits().on("words").submit("send");
    let (_, told, cx) = show(cx, column([area]));
    type_in(cx, "原文", "hi");
    assert_eq!(told.take().last(), Some(&words("hi")));
    cx.keys("enter");
    assert_eq!(told.take(), [act("send", "hi")]);
    assert_eq!(cx.need(Role::MultilineTextInput, "原文").value(), Some("hi"));
}

#[gpui::test]
fn a_text_area_submits_and_the_plugin_edits_it(cx: &mut TestAppContext) {
    let area = textarea("say", "回复").send(SendWhen::Enter).on("words").submit("send");
    let (page, told, cx) = show(cx, column([area.clone()]));
    type_in(cx, "回复", "好的");
    cx.wait(1_000);
    assert!(told.take().is_empty());
    cx.keys("enter");
    assert_eq!(told.take(), [act("send", "好的")]);
    set(&page, cx, column([area]));
    assert_eq!(cx.need(Role::MultilineTextInput, "回复").value(), Some("好的"));
    assert!(edit(&page, cx, "say", Edit::Set("换掉".into())));
    assert_eq!(cx.need(Role::MultilineTextInput, "回复").value(), Some("换掉"));
    assert!(edit(&page, cx, "say", Edit::Clear));
    assert_eq!(cx.need(Role::MultilineTextInput, "回复").value().unwrap_or_default(), "");
    set(&page, cx, column([button("空的")]));
    assert!(!edit(&page, cx, "say", Edit::Clear));
}

fn paste_picture(cx: &mut VisualTestContext, id: u8) {
    let picture = Image::from_bytes(ImageFormat::PNG, vec![id]);
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&picture)));
    cx.keys("secondary-v");
    cx.run_until_parked();
}

#[gpui::test]
fn a_pasted_picture_goes_to_the_plugin_after_the_words_typed_before_it(cx: &mut TestAppContext) {
    let area = textarea("note", "笔记").on("words").pictures(1).on_pictures("kept");
    let (page, told, cx) = show(cx, column([area]));
    type_in(cx, "笔记", "第一句");
    paste_picture(cx, 7);
    assert_eq!(told.take(), [words("第一句"), json!({ "action": "\"kept\"", "value": [7] })]);
    assert!(cx.node(Role::Image, "图片 1").is_none(), "it is the plugin's now");
    set(&page, cx, column([textarea("note", "笔记").on("words").pictures(0).on_pictures("kept")]));
    paste_picture(cx, 8);
    assert!(told.take().is_empty());

    let row = row_item("r", "行").extra(textarea("in-row", "批注").pictures(2).on_pictures("kept"));
    set(&page, cx, column([List::of("l", [row])]));
    cx.press(Role::MultilineTextInput, "批注");
    paste_picture(cx, 9);
    assert_eq!(told.take(), [json!({ "action": "\"kept\"", "list": "l", "row": "r", "value": [9] })]);
}

#[gpui::test]
fn clear_and_retrying_after_a_bad_picture_do_not_lock_the_textarea_quota(cx: &mut TestAppContext) {
    let area = textarea("note", "笔记").on("words").pictures(1).on_pictures("kept");
    let (page, told, cx) = show(cx, column([area]));
    cx.press(Role::MultilineTextInput, "笔记");
    let bad = Image::from_bytes(ImageFormat::PNG, Vec::new());
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&bad)));
    cx.keys("secondary-v");
    cx.run_until_parked();
    cx.need(Role::Alert, "没存上 · 图片打不开");
    assert!(told.take().is_empty());

    assert!(edit(&page, cx, "note", Edit::Clear));
    assert!(cx.node(Role::Alert, "没存上 · 图片打不开").is_none());

    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_image(&bad)));
    cx.keys("secondary-v");
    cx.run_until_parked();
    cx.need(Role::Alert, "没存上 · 图片打不开");

    paste_picture(cx, 11);
    assert_eq!(told.take(), [json!({ "action": "\"kept\"", "value": [11] })]);
    assert!(cx.node(Role::Alert, "图片够多了").is_none());
}

#[gpui::test]
fn a_text_area_inside_a_row_says_which_row(cx: &mut TestAppContext) {
    let row = row_item("r", "行").extra(textarea("in-row", "批注").send(SendWhen::Every).on("words"));
    let (_, told, cx) = show(cx, column([List::of("l", [row])]));
    type_in(cx, "批注", "好");
    assert_eq!(told.take().last(), Some(&json!({ "action": "\"words\"", "list": "l", "row": "r", "value": "好" })));
}

#[gpui::test]
fn a_picture_viewer_loads_from_the_plugin_and_tells_turns(cx: &mut TestAppContext) {
    let tree = column([viewer("art/big.png", "原图").height(300).on_turn("turned")]);
    let (page, told, cx) = show(cx, tree.clone());
    let asked = crate::widgets::pictures(cx);
    assert!(asked.borrow().iter().any(|key| key == "plug/art/big.png"), "{:?}", asked.borrow());
    cx.need(Role::Image, "原图");
    cx.press(Role::Button, "向右转");
    assert_eq!(told.take(), [act("turned", 1)]);
    set(&page, cx, tree);
    cx.press(Role::Button, "向右转");
    assert_eq!(told.take(), [act("turned", 2)]);
}

#[gpui::test]
fn code_and_changes_are_read_out(cx: &mut TestAppContext) {
    let made = column([
        Node::from(code("fn main() {}").language("rust")),
        diff("甲\n乙\n", "甲\n丙\n").name("a.txt").into(),
        diff_rows([DiffRow::Skipped(3), DiffRow::added(4, "丁".into())]).name("b.txt").into(),
    ]);
    let (_, _, cx) = show(cx, made);
    cx.need(Role::Code, "fn main() {}");
    let labels: Vec<_> = cx.nodes().iter().filter_map(|node| node.label().map(str::to_owned)).collect();
    for wanted in ["a.txt", "乙", "丙", "b.txt", "丁"] {
        assert!(labels.iter().any(|label| label.contains(wanted)), "{wanted}: {labels:?}");
    }
}

#[gpui::test]
fn a_link_in_markdown_is_handed_to_the_host(cx: &mut TestAppContext) {
    let links = std::rc::Rc::<std::cell::RefCell<Vec<String>>>::default();
    let given = std::rc::Rc::clone(&links);
    let cx = {
        let made = cx.add_window_view(move |window, cx| {
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
            let mut page = Page::new(move |event| {
                if let Event::Link(url) = event {
                    given.borrow_mut().push(url);
                }
            });
            page.set(column([markdown("[一个很长很长很长很长的链接](https://a.example/)")]).into(), window, cx);
            page
        });
        made.1
    };
    cx.run_until_parked();
    cx.redraw();
    cx.simulate_click(point(px(20.0), px(10.0)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(*links.borrow(), ["https://a.example/"]);
}

fn settings(shortcut: &str) -> Node {
    let rows = vec![
        Field::new("open", "打开", Control::shortcut(shortcut.into(), String::new())),
        Field::new("about", "简介", Control::long(String::new(), String::new(), 4)),
    ];
    column([form([Section::new(rows)]).on("changed").listening("listening")]).into()
}

#[gpui::test]
fn a_form_records_a_shortcut_and_takes_long_text(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, settings("Ctrl+K"));
    let recorded = secondary_alt(cx, "T");
    let listening = |on: bool| json!({ "action": "\"listening\"", "row": "open", "value": on });
    cx.press(Role::Button, "打开, Ctrl+K");
    assert_eq!(told.take(), [listening(true)]);
    cx.keys("secondary-alt-t");
    assert_eq!(told.take(), [listening(false), json!({ "action": "\"changed\"", "row": "open", "value": recorded })]);
    set(&page, cx, settings(&recorded));
    cx.press(Role::Button, &format!("打开, {recorded}"));
    told.take();
    set(&page, cx, column([button("别的")]));
    assert_eq!(told.take(), [listening(false)]);
    set(&page, cx, settings(""));
    type_in(cx, "简介", "你好");
    cx.wait(1_000);
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "about", "value": "你好" })]);
}

struct Holder {
    page: Option<Entity<Page>>,
}

impl gpui::Render for Holder {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement, Styled};
        app_kit::stage(app_kit::Theme::of(cx), gpui::div().size_full().children(self.page.clone()))
    }
}

#[gpui::test]
fn dropping_a_page_while_recording_a_shortcut_stops_listening(cx: &mut TestAppContext) {
    use gpui::AppContext;
    let told = crate::support::Told::default();
    let given = told.clone();
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let (holder, cx) = cx.add_window_view(|_, cx| Holder {
        page: Some(cx.new(|_| Page::new(move |event| given.push(event)))),
    });
    cx.simulate_accessibility_activation();
    let page = cx.update(|_, cx| holder.read(cx).page.clone().expect("page mounted"));
    set(&page, cx, settings("Ctrl+K"));
    drop(page);
    let listening = |on: bool| json!({ "action": "\"listening\"", "row": "open", "value": on });
    cx.press(Role::Button, "打开, Ctrl+K");
    assert_eq!(told.take(), [listening(true)]);
    cx.update(|_, cx| holder.update(cx, |holder, cx| {
        holder.page = None;
        cx.notify();
    }));
    cx.redraw();
    cx.run_until_parked();
    assert_eq!(told.take(), [listening(false)]);
}

fn named(value: &str) -> Node {
    let rows = vec![
        Field::new("name", "名字", Control::text(value.into(), String::new())),
        Field::new("go", "动手", Control::button("开始".into())),
    ];
    column([Node::from(form([Section::new(rows)]).on("changed")), button("保存").on("save").into()]).into()
}

#[gpui::test]
fn words_in_a_form_reach_the_plugin_before_a_button_clicked_at_once(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, named(""));
    let changed = |value: &str| json!({ "action": "\"changed\"", "row": "name", "value": value });
    cx.press(Role::TextInput, "名字");
    cx.simulate_input("阿屿");
    assert!(told.take().is_empty());
    cx.press(Role::Button, "保存");
    assert_eq!(told.take(), [changed("阿屿"), json!({ "action": "\"save\"" })]);
    cx.wait(1_000);
    assert!(told.take().is_empty());
    set(&page, cx, named("阿屿"));
    cx.press(Role::TextInput, "名字");
    cx.simulate_input("！");
    cx.press(Role::Button, "开始");
    cx.wait(1_000);
    let sent = told.take();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(sent[1], json!({ "action": "\"changed\"", "row": "go", "value": null }));
    assert!(sent[0]["value"].as_str().is_some_and(|value| value.contains('！')), "{sent:?}");
}
