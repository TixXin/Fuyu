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
    assert_eq!(told.take(), [json!({ "action": "\"changed\"", "row": "volume", "value": 30.0 })]);
}
