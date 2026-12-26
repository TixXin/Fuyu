use app_kit::Live;
use fuyu_view::{Amount, Opt, Span, Tab, Text, button, choice, column, progress, row, slider, tabs, toggle};
use gpui::{Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, act, set, show};

#[gpui::test]
fn each_control_hands_back_the_value_a_plugin_reads(cx: &mut TestAppContext) {
    let tree = column([
        fuyu_view::Node::from(toggle("响铃", true).on("ring")),
        choice("声音", [Opt::new("bell", "铃声"), Opt::new("wood", "木鱼")]).pick("bell").on("sound").into(),
        choice("星期", [Opt::new("mon", "周一"), Opt::new("tue", "周二")]).multiple().pick("mon").on("days").into(),
        tabs("a", [Tab { id: "a".into(), label: "进行中".into(), ..Tab::default() }, Tab { id: "b".into(), label: "完成".into(), ..Tab::default() }]).on("tab").into(),
        button("开始").on("start").into(),
    ]);
    let (_, told, cx) = show(cx, tree);
    cx.press(Role::Switch, "响铃");
    assert_eq!(told.take(), [act("ring", false)]);
    cx.press(Role::RadioButton, "木鱼");
    assert_eq!(told.take(), [act("sound", json!(["wood"]))]);
    cx.press(Role::CheckBox, "周二");
    assert_eq!(told.take(), [act("days", json!(["mon", "tue"]))]);
    cx.press(Role::Tab, "完成");
    assert_eq!(told.take(), [act("tab", "b")]);
    cx.press(Role::Button, "开始");
    assert_eq!(told.take(), [json!({ "action": "\"start\"" })]);
}

#[gpui::test]
fn a_sealed_button_hands_on_its_seal_only_once_it_has_been_there_a_while(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, column([button("允许").on("allow").seals("the-seal")]));
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(600);
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [json!({ "act": { "action": "\"allow\"" }, "seal": "the-seal" })]);
    set(&page, cx, column([button("允许").on("allow").seals("the-next")]));
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(600);
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [json!({ "act": { "action": "\"allow\"" }, "seal": "the-next" })]);
}

#[gpui::test]
fn a_slider_tells_once_it_rests_unless_it_is_live(cx: &mut TestAppContext) {
    let tree = column([slider("音量", 0.0, 100.0, 50.0).on("volume"), slider("亮度", 0.0, 100.0, 20.0).live().on("light")]);
    let (_, told, cx) = show(cx, tree);
    cx.keys("tab right right");
    assert!(told.take().is_empty());
    cx.wait(1000);
    let after = told.take();
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0]["action"], "\"volume\"");
    assert!(after[0]["value"].is_number());
    cx.keys("tab right");
    let moving = told.take();
    assert_eq!(moving.len(), 1, "{moving:?}");
    assert_eq!(moving[0]["action"], "\"light\"");
    cx.wait(1000);
    assert!(told.take().is_empty());
}

#[gpui::test]
fn a_bound_slider_drives_the_channel_while_it_moves(cx: &mut TestAppContext) {
    let tree = column([fuyu_view::Node::from(slider("音量", 0.0, 100.0, 0.0).bind("volume/output").on("volume")), progress("电量", Amount::Live("battery".into())).into()]);
    let (page, told, cx) = show(cx, tree);
    assert_eq!(cx.update(|_, cx| page.read(cx).channels()), ["battery", "volume/output"]);
    cx.update(|_, cx| page.update(cx, |page, cx| assert!(page.set_live("volume/output", Live::number(40.0), cx))));
    cx.update(|_, cx| page.update(cx, |page, cx| assert!(page.set_live("battery", Live::number(0.25), cx))));
    cx.redraw();
    assert_eq!(cx.need(Role::Slider, "音量").numeric_value(), Some(40.0));
    assert_eq!(cx.need(Role::ProgressIndicator, "电量").numeric_value(), Some(25.0));
    cx.keys("tab home");
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 0.0 })]);
    cx.wait(1000);
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 0.0, "final": true }), act("volume", 0.0)]);
    cx.keys("right left");
    told.take();
    cx.wait(1000);
    assert_eq!(told.take(), [json!({ "drive": "volume/output", "value": 0.0, "final": true }), act("volume", 0.0)]);
    set(&page, cx, column([toggle("静音", false).on("mute")]));
    assert!(cx.update(|_, cx| page.read(cx).channels()).is_empty());
}

#[gpui::test]
fn a_button_waiting_for_a_second_click_keeps_its_place_when_the_tree_shifts(cx: &mut TestAppContext) {
    let delete = |id: &str| {
        let mut delete = button("删除").confirm(format!("确定删 {id}")).on(format!("delete {id}"));
        delete.name = format!("删除 {id}");
        delete
    };
    let (page, told, cx) = show(cx, row([delete("乙")]));
    cx.press(Role::Button, "删除 乙");
    cx.wait(300);
    assert!(told.take().is_empty());
    set(&page, cx, row([delete("甲"), delete("乙")]));
    cx.need(Role::Button, "删除 甲");
    cx.press(Role::Button, "确定删 乙");
    assert_eq!(told.take(), [json!({ "action": "\"delete 乙\"" })]);
}

#[gpui::test]
fn a_link_in_the_text_is_handed_to_the_host(cx: &mut TestAppContext) {
    let (_, told, cx) = show(cx, column([Text::rich([Span::new("看"), Span::new("文档").link("https://fuyu.tix.xin")])]));
    cx.press(Role::Link, "文档");
    assert_eq!(told.take(), [json!({ "link": "https://fuyu.tix.xin" })]);
}

#[gpui::test]
fn tabs_are_read_out_by_their_name_or_a_plain_one(cx: &mut TestAppContext) {
    let items = || [Tab { id: "a".into(), label: "进行中".into(), ..Tab::default() }];
    let (_, _, cx) = show(cx, column([tabs("a", items()).name("待办范围").on("scope"), tabs("a", items()).on("other")]));
    cx.need(Role::TabList, "待办范围");
    cx.need(Role::TabList, "标签页");
}

#[gpui::test]
fn a_running_slider_walks_without_a_new_tree(cx: &mut TestAppContext) {
    let from = cx.executor().utc_now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis() as u64;
    let (_, told, cx) = show(cx, slider("进度", 0.0, 90_000.0, 60_000.0).step(1000.0).runs(from, 1.0).clock().wheel(-5000.0).on("seek"));
    assert_eq!(cx.need(Role::Slider, "进度").value(), Some("01:00"));
    cx.wait(1000);
    cx.wait(1000);
    assert_eq!(cx.need(Role::Slider, "进度").value(), Some("01:02"));
    assert!(told.take().is_empty());
    cx.keys("tab right");
    cx.wait(1000);
    assert_eq!(told.take(), [act("seek", 63_000.0)]);
}
