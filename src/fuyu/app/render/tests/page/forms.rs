use fuyu_view::{Control, Field, Node, Section, column, form, text};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, set, show};

fn settings(sound: bool) -> fuyu_view::Form {
    form([Section::new(vec![Field::new("sound", "响一声", Control::Toggle(sound)), Field::new("test", "试听", Control::button("播放".into()))]).with_title("提醒".into())])
    .on("changed")
}

#[gpui::test]
fn a_form_change_names_its_row(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([settings(true)]));
    cx.press(Role::Switch, "响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": false })]);
    cx.press(Role::Button, "播放");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "test", "value": null })]);
}

#[gpui::test]
fn matching_fields_in_different_list_rows_keep_both_identities(cx: &mut TestAppContext) {
    let row = |id: &str, name: &str| {
        let rows = vec![Field::new("sound", name, Control::Toggle(false))];
        let fields = form([Section::new(rows)]).on("changed");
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
        Field::new("name", "名字", Control::text(String::new(), String::new())),
        Field::new("save", "确认", Control::button("保存".into())),
    ];
    let fields = form([Section::new(rows)]).on("changed");
    let (_, told, cx) = show(cx, fuyu_view::List::of("users", [fuyu_view::row_item("a", "用户").extra(fields)]));
    cx.press(Role::TextInput, "名字");
    cx.simulate_input("阿屿");
    cx.press(Role::Button, "保存");
    cx.wait(1_000);
    assert_eq!(told.take(), [
        json!({ "action": "\"changed\"", "list": "users", "row": "a", "value": { "field": "name", "value": "阿屿" } }),
        json!({ "action": "\"changed\"", "list": "users", "row": "a", "value": { "field": "save", "value": null } }),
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
    let second = form([Section::new(vec![Field::new("light", "亮灯", Control::Toggle(false))])]).on("changed");
    let (page, told, cx) = show(cx, column([Node::from(settings(true)), second.clone().into()]));
    cx.press(Role::Switch, "亮灯");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "light", "value": true })]);
    set(&page, cx, column([Node::from(text("新的一行")), settings(true).into(), second.into()]));
    cx.need(Role::Switch, "响一声");
    cx.need(Role::Switch, "亮灯");
}

#[gpui::test]
fn a_bound_slider_in_a_form_drives_the_channel_and_names_its_row(cx: &mut TestAppContext) {
    let volume = Control::slider(20.0, 0.0, 100.0, 10.0, "volume/output".into());
    let tree = column([form([Section::new(vec![Field::new("volume", "音量", volume)])]).on("changed")]);
    let (page, told, cx) = show(cx, tree);
    assert_eq!(cx.update(|_, cx| page.read(cx).channels()), ["volume/output"]);
    cx.keys("tab right");
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 30.0 })]);
    cx.wait(1000);
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 30.0, "final": true }), json!({ "action": "\"changed\"", "row": "volume", "value": 30.0 })]);
}

#[gpui::test]
fn a_field_with_a_default_can_be_put_back(cx: &mut TestAppContext) {
    let minutes = Control::number(30.0, 1.0, 60.0, 1.0);
    let rows = vec![
        Field::new("sound", "响一声", Control::Toggle(false)).with_default(true),
        Field::new("length", "分钟", minutes).with_default(25),
        Field::new("light", "亮灯", Control::Toggle(true)).with_default(true),
        Field::new("odd", "闪一下", Control::Toggle(true)).with_default("yes"),
    ];
    let (_, told, cx) = show(cx, column([form([Section::new(rows)]).on("changed")]));
    assert!(cx.node(Role::Button, "恢复默认 亮灯").is_none());
    assert!(cx.node(Role::Button, "恢复默认 闪一下").is_none());
    cx.press(Role::Button, "恢复默认 响一声");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "sound", "value": true })]);
    cx.press(Role::Button, "恢复默认 分钟");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "length", "value": 25.0 })]);
}

#[gpui::test]
fn a_bound_slider_in_a_form_can_be_put_back_too(cx: &mut TestAppContext) {
    let volume = Control::slider(20.0, 0.0, 100.0, 10.0, "volume/output".into());
    let rows = vec![Field::new("volume", "音量", volume).with_default(50)];
    let (_, told, cx) = show(cx, column([form([Section::new(rows)]).on("changed")]));
    cx.press(Role::Button, "恢复默认 音量");
    assert!(told.take().contains(&json!({ "action": "\"changed\"", "row": "volume", "value": 50.0 })));
}

#[gpui::test]
fn backspacing_to_the_original_form_text_after_an_early_hand_over_notifies_the_plugin(cx: &mut TestAppContext) {
    let make = |name: &str, at: &str| {
        let rows = vec![
            Field::new("name", "名字", Control::text(name.into(), String::new())),
            Field::new("at", "时间", Control::time(at.into())),
        ];
        column([
            Node::from(form([Section::new(rows)]).on("changed")),
            fuyu_view::button("保存").shortcut("Ctrl+Enter").on("save").into(),
        ])
    };
    let (page, told, cx) = show(cx, make("abc", "08:00"));
    cx.press(Role::TextInput, "名字");
    cx.keys("end");
    cx.simulate_input("d");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [
        json!({ "action": "\"changed\"", "row": "name", "value": "abcd" }),
        json!({ "action": "\"save\"" }),
    ]);
    set(&page, cx, make("abcd", "08:00"));
    cx.wait(500);
    assert!(told.take().is_empty());

    cx.simulate_input("e");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [
        json!({ "action": "\"changed\"", "row": "name", "value": "abcde" }),
        json!({ "action": "\"save\"" }),
    ]);
    set(&page, cx, make("abcde", "08:00"));
    cx.keys("backspace");
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "name", "value": "abcd" })]);
    cx.simulate_input("e");
    cx.wait(500);
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "name", "value": "abcde" })]);

    cx.press(Role::TextInput, "时间");
    cx.keys("secondary-a");
    cx.simulate_input("09:30");
    cx.keys("secondary-enter");
    assert_eq!(told.take(), [
        json!({ "action": "\"changed\"", "row": "at", "value": "09:30" }),
        json!({ "action": "\"save\"" }),
    ]);
    cx.keys("secondary-a");
    cx.simulate_input("9:");
    assert!(told.take().is_empty());
}

#[gpui::test]
fn a_path_picker_does_not_write_into_a_switched_or_changed_form(cx: &mut TestAppContext) {
    let tab_a = |disabled: &str, folder: bool| {
        let row = Field::new("dir", "目录", Control::path(String::new(), folder)).with_disabled(disabled.into());
        column([form([Section::new(vec![row]).with_title("标签甲".into())]).on("set")])
    };
    let tab_b = || {
        let row = Field::new("dir", "目录", Control::path(String::new(), true));
        column([form([Section::new(vec![row]).with_title("标签乙".into())]).on("set")])
    };

    let (page, told, cx) = show(cx, tab_a("", true));
    cx.press(Role::Button, "选择… 目录");
    assert!(cx.cx.did_prompt_for_paths());
    set(&page, cx, tab_b());
    cx.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("wrong-tab")]));
    cx.run_until_parked();
    assert!(told.take().is_empty());

    set(&page, cx, tab_a("", true));
    cx.wait(300);
    cx.press(Role::Button, "选择… 目录");
    assert!(cx.cx.did_prompt_for_paths());
    set(&page, cx, tab_a("锁定", true));
    cx.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("disabled-row")]));
    cx.run_until_parked();
    assert!(told.take().is_empty());

    set(&page, cx, tab_a("", true));
    cx.wait(300);
    cx.press(Role::Button, "选择… 目录");
    assert!(cx.cx.did_prompt_for_paths());
    set(&page, cx, tab_a("", false));
    cx.cx.simulate_path_prompt_response(|_| Some(vec![std::path::PathBuf::from("folder-changed")]));
    cx.run_until_parked();
    assert!(told.take().is_empty());
}
