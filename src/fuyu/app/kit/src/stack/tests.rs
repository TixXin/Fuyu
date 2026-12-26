use gpui::TestAppContext;

use super::*;
use crate::{text::Text, testing::{Log, Seen, show}};

#[gpui::test]
fn a_titled_part_folds_and_says_so(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Stack::new("part").title("已完成").open(false).on_open(move |open, _, _| log.add(open)).child(Text::plain("inside", "里面"))
    });
    assert_eq!(cx.need(Role::Button, "已完成").is_expanded(), Some(false));
    assert!(cx.node(Role::Label, "里面").is_none());
    cx.press(Role::Button, "已完成");
    cx.need(Role::Label, "里面");
    cx.keys("tab enter");
    assert!(cx.node(Role::Label, "里面").is_none());
    assert_eq!(log.take(), [true, false]);
}

#[gpui::test]
fn a_row_turns_into_a_column_when_it_is_too_narrow(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| {
        let pair = |id: &'static str, width: f32| {
            div().w(px(width)).child(Stack::new(id).across().narrow(200.0).child(Text::plain("a", format!("{id}甲"))).child(Text::plain("b", format!("{id}乙"))))
        };
        div().child(pair("宽", 300.0)).child(pair("窄", 150.0))
    });
    let mut top = |label: &str| cx.need(Role::Label, label).bounds().unwrap().y0;
    assert_eq!(top("宽甲"), top("宽乙"));
    assert!(top("窄甲") < top("窄乙"));
}

#[gpui::test]
fn a_block_that_can_be_pressed_is_a_button(cx: &mut TestAppContext) {
    let log = Log::default();
    let given = log.clone();
    let cx = show(cx, move |_, _| {
        let log = given.clone();
        Stack::new("card").fill(Fill::Card).name("打开天气").on_press(move |_, _| log.add(())).child(Text::plain("t", "晴"))
    });
    cx.press(Role::Button, "打开天气");
    cx.keys("tab enter");
    assert_eq!(log.take().len(), 2);
}

#[gpui::test]
fn a_tip_is_read_out_too(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| Stack::new("s").name("额度").tip("明天零点重置"));
    assert_eq!(cx.need(Role::Group, "额度").description(), Some("明天零点重置"));
}
