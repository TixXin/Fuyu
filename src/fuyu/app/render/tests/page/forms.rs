use fuyu_view::{Control, Field, Node, Section, column, form, text};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, set, show};

fn settings(sound: bool) -> fuyu_view::Form {
    form([Section {
        title: "提醒".into(),
        rows: vec![Field::new("sound", "响一声", Control::Toggle(sound)), Field::new("test", "试听", Control::Button { label: "播放".into() })],
        ..Section::default()
    }])
    .on("changed")
}

#[gpui::test]
fn a_form_change_names_its_row(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([settings(true)]));
    cx.press(Role::Switch, "响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": false })]);
    cx.press(Role::Button, "播放");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "test" })]);
}

#[gpui::test]
fn matching_fields_in_different_list_rows_keep_both_identities(cx: &mut TestAppContext) {
    let row = |id: &str, name: &str| {
        let rows = vec![Field::new("sound", name, Control::Toggle(false))];
        let fields = form([Section { rows, ..Section::default() }]).on("changed");
        fuyu_view::row_item(id, name).extra(fields)
    };
    let (_, told, cx) = show(cx, fuyu_view::List::of("alarms", [row("a", "早上"), row("b", "晚上")]));
    for (id, name) in [("b", "晚上"), ("a", "早上")] {
        cx.press(Role::Switch, name);
        assert_eq!(told.take(), [json!({ "action": "\"changed\"", "list": "alarms", "row": id, "value": { "field": "sound", "value": true } })]);
    }
}

#[gpui::test]
fn flushing_a_nested_text_field_before_a_button_keeps_the_outer_row(cx: &mut TestAppContext) {
    let rows = vec![
        Field::new("name", "名字", Control::Text { value: String::new(), placeholder: String::new() }),
        Field::new("save", "确认", Control::Button { label: "保存".into() }),
    ];
    let fields = form([Section { rows, ..Section::default() }]).on("changed");
    let (_, told, cx) = show(cx, fuyu_view::List::of("users", [fuyu_view::row_item("a", "用户").extra(fields)]));
    cx.press(Role::TextInput, "名字");
    cx.simulate_input("阿屿");
    cx.press(Role::Button, "保存");
    cx.wait(1_000);
    assert_eq!(told.take(), [
        json!({ "action": "\"changed\"", "list": "users", "row": "a", "value": { "field": "name", "value": "阿屿" } }),
        json!({ "action": "\"changed\"", "list": "users", "row": "a", "value": { "field": "save" } }),
    ]);
}

#[gpui::test]
fn a_change_the_plugin_did_not_take_goes_back(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([settings(true)]));
    cx.press(Role::Switch, "响一声");
    set(&page, cx, column([settings(true)]));
    told.take();
    cx.press(Role::Switch, "响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": false })]);
}

#[gpui::test]
fn two_forms_with_one_action_stay_apart(cx: &mut TestAppContext) {
    let second = form([Section { rows: vec![Field::new("light", "亮灯", Control::Toggle(false))], ..Section::default() }]).on("changed");
    let (page, told, cx) = show(cx, column([Node::from(settings(true)), second.clone().into()]));
    cx.press(Role::Switch, "亮灯");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "light", "value": true })]);
    set(&page, cx, column([Node::from(text("新的一行")), settings(true).into(), second.into()]));
    cx.need(Role::Switch, "响一声");
    cx.need(Role::Switch, "亮灯");
}

#[gpui::test]
fn a_bound_slider_in_a_form_drives_the_channel_and_names_its_row(cx: &mut TestAppContext) {
    let volume = Control::Slider { value: 20.0, min: 0.0, max: 100.0, step: 10.0, bind: "volume/output".into() };
    let tree = column([form([Section { rows: vec![Field::new("volume", "音量", volume)], ..Section::default() }]).on("changed")]);
    let (page, told, cx) = show(cx, tree);
    assert_eq!(cx.update(|_, cx| page.read(cx).channels()), ["volume/output"]);
    cx.keys("tab right");
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 30.0 })]);
    cx.wait(1000);
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 30.0, "final": true }), json!({ "action": "\"changed\"", "row": "volume", "value": 30.0 })]);
}

#[gpui::test]
fn a_field_with_a_default_can_be_put_back(cx: &mut TestAppContext) {
    let minutes = Control::Number { value: 30.0, min: 1.0, max: 60.0, step: 1.0 };
    let rows = vec![
        Field::new("sound", "响一声", Control::Toggle(false)).with_default(true),
        Field::new("length", "分钟", minutes).with_default(25),
        Field::new("light", "亮灯", Control::Toggle(true)).with_default(true),
        Field::new("odd", "闪一下", Control::Toggle(true)).with_default("yes"),
    ];
    let (_, told, cx) = show(cx, column([form([Section { rows, ..Section::default() }]).on("changed")]));
    assert!(cx.node(Role::Button, "恢复默认 亮灯").is_none());
    assert!(cx.node(Role::Button, "恢复默认 闪一下").is_none());
    cx.press(Role::Button, "恢复默认 响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": true })]);
    cx.press(Role::Button, "恢复默认 分钟");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "length", "value": 25.0 })]);
}

#[gpui::test]
fn a_bound_slider_in_a_form_can_be_put_back_too(cx: &mut TestAppContext) {
    let volume = Control::Slider { value: 20.0, min: 0.0, max: 100.0, step: 10.0, bind: "volume/output".into() };
    let rows = vec![Field::new("volume", "音量", volume).with_default(50)];
    let (_, told, cx) = show(cx, column([form([Section { rows, ..Section::default() }]).on("changed")]));
    cx.press(Role::Button, "恢复默认 音量");
    assert!(told.take().contains(&json!({ "action": "\"changed\"", "row": "volume", "value": 50.0 })));
}
