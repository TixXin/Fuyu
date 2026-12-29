use std::sync::Arc;

use app_kit::{Live, slider::{SlideEvent, SlidePhase}};
use app_render::{DriveValue, Event};
use fuyu_view::{Amount, Opt, Span, Tab, Text, button, choice, column, progress, row, slider, tabs, toggle};
use gpui::{Modifiers, MouseButton, Role, TestAppContext};
use serde_json::json;

use crate::support::{Seen, act, set, show};

#[gpui::test]
fn each_control_hands_back_the_value_a_plugin_reads(cx: &mut TestAppContext) {
    let tree = column([
        fuyu_view::Node::from(toggle("响铃", true).on("ring")),
        choice("声音", [Opt::new("bell", "铃声"), Opt::new("wood", "木鱼")]).pick("bell").on("sound").into(),
        choice("星期", [Opt::new("mon", "周一"), Opt::new("tue", "周二")]).multiple().pick("mon").on("days").into(),
        tabs("a", [Tab::new().with_id("a".into()).with_label("进行中".into()), Tab::new().with_id("b".into()).with_label("完成".into())]).on("tab").into(),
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
    assert_eq!(told.take(), [
        json!({ "drive": "volume/output", "value": 40.0, "final": false, "phase": "Start", "origin": 40.0 }),
        json!({ "drive": "volume/output", "value": 0.0, "final": false, "phase": "Move", "origin": 40.0 }),
    ]);
    cx.wait(1000);
    let commit = json!({ "drive": "volume/output", "value": 0.0, "final": true, "phase": "Commit", "origin": 40.0 });
    assert_eq!(told.take(), [commit.clone(), act("volume", 0.0)]);
    cx.keys("right left");
    told.take();
    cx.wait(1000);
    assert_eq!(told.take(), [commit, act("volume", 0.0)]);
    set(&page, cx, column([toggle("静音", false).on("mute")]));
    assert!(cx.update(|_, cx| page.read(cx).channels()).is_empty());
}

fn slide(event: &Event, writer: &Arc<str>, phase: SlidePhase) -> SlideEvent {
    let Event::Drive { channel, value: DriveValue::Slide(slide), final_value } = event else { panic!("{event:?}") };
    assert!(Arc::ptr_eq(channel, writer));
    assert_eq!(slide.phase, phase);
    assert_eq!(*final_value, phase == SlidePhase::Commit);
    *slide
}

#[gpui::test]
fn the_keyboard_and_mouse_share_one_slide_through_echo_and_release(cx: &mut TestAppContext) {
    let tree = slider("音量", 0.0, 1.0, 0.0).step(0.25).bind("audio.volume").live().on("set");
    let (page, told, cx) = show(cx, tree);
    let writer = cx.update(|_, cx| {
        page.update(cx, |page, cx| assert!(page.set_live("audio.volume", Live::number(0.5), cx)));
        page.read(cx).writers().active().next().unwrap().clone()
    });
    let middle = cx.middle(Role::Slider, "音量");
    cx.keys("tab right");
    let first = told.events();
    assert_eq!(first.len(), 2, "{first:?}");
    let start = slide(&first[0], &writer, SlidePhase::Start);
    assert_eq!((start.origin, start.start), (Some(0.5), 0.5));
    let moved = SlideEvent { phase: SlidePhase::Move, value: 0.75, ..start };
    assert_eq!(slide(&first[1], &writer, SlidePhase::Move), moved);
    cx.update(|_, cx| page.update(cx, |page, cx| assert!(page.set_live("audio.volume", Live::number(0.75), cx))));
    cx.redraw();
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.keys("right");
    cx.wait(1000);
    let during = told.events();
    assert_eq!(during.len(), 2, "{during:?}");
    assert_eq!(slide(&during[0], &writer, SlidePhase::Move), SlideEvent { value: 0.5, ..moved });
    assert_eq!(slide(&during[1], &writer, SlidePhase::Move), moved);
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.wait(1000);
    let released = told.events();
    assert_eq!(released.len(), 2, "{released:?}");
    assert_eq!(slide(&released[0], &writer, SlidePhase::Commit), SlideEvent { phase: SlidePhase::Commit, ..moved });
    assert!(matches!(&released[1], Event::Act(action) if action.value == Some(json!(0.75))));
}

#[gpui::test]
fn unchanged_and_escape_keep_the_raw_reading_and_do_not_act(cx: &mut TestAppContext) {
    let tree = slider("读数", 0.25, 1.0, 0.5).step(0.25).bind("position").on("set");
    let (page, told, cx) = show(cx, tree);
    let writer = cx.update(|_, cx| {
        page.update(cx, |page, cx| assert!(page.set_live("position", Live::number(0.1), cx)));
        page.read(cx).writers().active().next().unwrap().clone()
    });
    let middle = cx.middle(Role::Slider, "读数");
    cx.keys("tab home");
    cx.wait(1000);
    let rest = told.events();
    assert_eq!(rest.len(), 2, "{rest:?}");
    let start = slide(&rest[0], &writer, SlidePhase::Start);
    assert_eq!((start.origin, start.start), (Some(0.1), 0.25));
    assert_eq!(slide(&rest[1], &writer, SlidePhase::Unchanged), SlideEvent { phase: SlidePhase::Unchanged, ..start });
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.keys("escape");
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    cx.wait(1000);
    let cancelled = told.events();
    assert_eq!(cancelled.len(), 3, "{cancelled:?}");
    let again = slide(&cancelled[0], &writer, SlidePhase::Start);
    assert_eq!(again.id.control, start.id.control);
    assert_ne!(again.id.sequence, start.id.sequence);
    let moved = slide(&cancelled[1], &writer, SlidePhase::Move);
    assert_eq!((moved.id, moved.origin), (again.id, Some(0.1)));
    assert_eq!(slide(&cancelled[2], &writer, SlidePhase::Cancel), SlideEvent { phase: SlidePhase::Cancel, ..moved });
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
    let items = || [Tab::new().with_id("a".into()).with_label("进行中".into())];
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
