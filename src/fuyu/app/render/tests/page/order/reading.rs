use app_render::Page;
use fuyu_api::Edit;
use fuyu_view::{Amount, Button, Node, Opt, button, choice, column, popover, progress};
use gpui::{
    Entity, InputEvent, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, Role, TestAppContext, VisualTestContext,
};
use serde_json::{Value, json};

use crate::support::{Seen, act, set, show};
use super::{middle, pressed, tree, typed};

mod bindings;

fn save(seal: &str) -> Button {
    button("允许").after_reading().on("saved").seals(seal)
}

fn from_wire(seal: &str) -> Button {
    let wire = json!({ "button": {
        "label": "允许", "after_reading": true, "on": "\"saved\"", "seal": seal,
    } });
    let Node::Button(button) = serde_json::from_value(wire).unwrap() else { panic!("按钮声明") };
    button
}

fn sent(seal: &str) -> Value {
    if seal.is_empty() { pressed() } else { json!({ "act": pressed(), "seal": seal }) }
}

fn frame(save: Button, value: f64) -> Node {
    column([Node::from(progress("进度", Amount::Value(value))), save.into()]).into()
}

fn at(slot: &str, save: Button) -> Node {
    match slot {
        "root" => save.into(),
        "stack" => frame(save, 0.2),
        "content" => popover("详情", button("展开"), save).into(),
        _ => unreachable!(),
    }
}

fn reveal(slot: &str, cx: &mut VisualTestContext) {
    if slot == "content" && cx.node(Role::Dialog, "详情").is_none() {
        cx.press(Role::Button, "展开");
        cx.need(Role::Dialog, "详情");
    }
}

fn revoke(page: &Entity<Page>, cx: &mut VisualTestContext) {
    page.update(cx, |page, cx| {
        page.set_read(false, cx);
        page.set_read(true, cx);
    });
    cx.redraw();
}

fn down(position: Point<Pixels>) -> MouseDownEvent {
    MouseDownEvent { position, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1, first_mouse: false }
}

fn up(position: Point<Pixels>) -> MouseUpEvent {
    MouseUpEvent { position, modifiers: Modifiers::default(), button: MouseButton::Left, click_count: 1 }
}

#[gpui::test]
fn withdrawal_before_mouse_up_in_the_same_frame_keeps_the_draft_pending(cx: &mut TestAppContext) {
    for seal in ["", "draft"] {
        for restore in [false, true] {
            let (page, told, cx) = show(cx, tree(save(seal)));
            cx.wait(600);
            let position = middle(cx, "允许");
            cx.update(|window, cx| {
                page.update(cx, |page, cx| assert!(page.edit("title", Edit::Insert("abc".into()), window, cx)));
                window.dispatch_event(down(position).to_platform_input(), cx);
                page.update(cx, |page, cx| {
                    page.set_read(false, cx);
                    if restore {
                        page.set_read(true, cx);
                    }
                });
                window.dispatch_event(up(position).to_platform_input(), cx);
                assert!(told.take().is_empty());
            });
            cx.redraw();
            assert!(told.take().is_empty());
            if !restore {
                assert!(cx.need(Role::Button, "允许").is_disabled());
                cx.press(Role::Button, "允许");
                assert!(told.take().is_empty());
                page.update(cx, |page, cx| page.set_read(true, cx));
            }
            cx.wait(600);
            cx.press(Role::Button, "允许");
            assert_eq!(told.take(), [act("typed", "abc"), sent(seal)]);
            cx.wait(400);
            assert!(told.take().is_empty());
        }
    }
}

#[gpui::test]
fn repaint_before_mouse_up_drops_the_old_press_and_allows_one_new_click(cx: &mut TestAppContext) {
    for slot in ["root", "stack", "content"] {
        for save in [save(""), from_wire("draft")] {
            let seal = save.seal.clone();
            let (page, told, cx) = show(cx, at(slot, save));
            reveal(slot, cx);
            cx.wait(600);
            let position = middle(cx, "允许");
            cx.simulate_event(down(position));
            revoke(&page, cx);
            cx.wait(600);
            cx.simulate_event(up(position));
            assert!(told.take().is_empty(), "{slot}");
            reveal(slot, cx);
            if !seal.is_empty() {
                cx.wait(600);
            }
            cx.press(Role::Button, "允许");
            assert_eq!(told.take(), [sent(&seal)], "{slot}");
        }
    }
}

#[gpui::test]
fn painting_the_unread_frame_does_not_let_a_late_release_start_another_question(cx: &mut TestAppContext) {
    let (page, told, cx) = show(cx, save("draft").confirm("确认"));
    cx.wait(600);
    let position = middle(cx, "允许");
    cx.simulate_event(down(position));
    page.update(cx, |page, cx| page.set_read(false, cx));
    assert!(cx.need(Role::Button, "允许").is_disabled());
    cx.wait(400);
    page.update(cx, |page, cx| page.set_read(false, cx));
    cx.redraw();
    cx.wait(150);
    page.update(cx, |page, cx| page.set_read(true, cx));
    assert!(!cx.need(Role::Button, "允许").is_disabled());
    cx.simulate_event(up(position));
    assert!(told.take().is_empty());
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(300);
    cx.press(Role::Button, "确认");
    assert_eq!(told.take(), [sent("draft")]);
}

#[gpui::test]
fn a_restored_read_cannot_reuse_the_first_confirmation_or_the_held_second_click(cx: &mut TestAppContext) {
    for slot in ["root", "stack", "content"] {
        for holding in [false, true] {
            let save = from_wire("").confirm("再按一次");
            let (page, told, cx) = show(cx, at(slot, save.clone()));
            reveal(slot, cx);
            cx.press(Role::Button, "允许");
            cx.wait(300);
            let position = middle(cx, "再按一次");
            if holding {
                cx.simulate_event(down(position));
            }
            revoke(&page, cx);
            set(&page, cx, at(slot, save));
            if holding {
                cx.simulate_event(up(position));
            }
            assert!(told.take().is_empty(), "{slot}");
            reveal(slot, cx);
            assert!(cx.node(Role::Button, "再按一次").is_none(), "{slot}");
            cx.press(Role::Button, "允许");
            assert!(told.take().is_empty());
            cx.wait(300);
            cx.press(Role::Button, "再按一次");
            assert_eq!(told.take(), [pressed()]);
        }
    }
}

#[gpui::test]
fn identical_words_and_actions_still_require_two_new_activations(cx: &mut TestAppContext) {
    let same = || save("").confirm("允许");
    let (page, told, cx) = show(cx, same());
    cx.press(Role::Button, "允许");
    cx.wait(300);
    let position = middle(cx, "允许");
    cx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.set_read(false, cx);
            page.set(same().into(), window, cx);
            page.set_read(true, cx);
        });
        window.dispatch_event(down(position).to_platform_input(), cx);
        window.dispatch_event(up(position).to_platform_input(), cx);
        assert!(told.take().is_empty());
    });
    cx.redraw();
    cx.wait(300);
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.wait(300);
    cx.press(Role::Button, "允许");
    assert_eq!(told.take(), [pressed()]);
}

#[gpui::test]
fn ordinary_redraws_preserve_the_delay_focus_and_confirmation(cx: &mut TestAppContext) {
    for (seal, delay, wait) in [("draft", 0, 500), ("", 900, 900)] {
        let save = || save(seal).with_delay_ms(delay).confirm("确认");
        let (page, told, cx) = show(cx, frame(save(), 0.1));
        cx.wait(wait - 100);
        page.update(cx, |page, cx| page.set_read(true, cx));
        set(&page, cx, frame(save(), 0.4));
        assert!(cx.need(Role::Button, "允许").is_disabled());
        cx.wait(150);
        assert!(!cx.need(Role::Button, "允许").is_disabled());
        cx.keys("tab enter");
        cx.need(Role::Button, "确认");
        let focus = cx.update(|window, cx| window.focused(cx).unwrap());
        for value in [0.5, 0.7, 0.9] {
            page.update(cx, |page, cx| page.set_read(true, cx));
            set(&page, cx, frame(save(), value));
            assert!(cx.update(|window, _| focus.is_focused(window)));
            cx.need(Role::Button, "确认");
        }
        assert!(told.take().is_empty());
        cx.wait(300);
        cx.keys("space");
        assert_eq!(told.take(), [sent(seal)]);
    }
}

#[gpui::test]
fn a_held_activation_key_cannot_finish_after_withdrawal_or_loss_of_focus(cx: &mut TestAppContext) {
    for key in ["space", "enter"] {
        for blur in [false, true] {
            let (page, told, cx) = show(cx, save("").confirm("确认"));
            cx.keys("tab enter");
            cx.need(Role::Button, "确认");
            cx.wait(300);
            let keystroke = Keystroke::parse(key).unwrap();
            cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
            if blur {
                cx.update(|window, cx| window.blur(cx));
            }
            revoke(&page, cx);
            cx.simulate_event(KeyUpEvent { keystroke });
            assert!(told.take().is_empty());
            cx.press(Role::Button, "允许");
            assert!(told.take().is_empty());
            cx.wait(300);
            cx.press(Role::Button, "确认");
            assert_eq!(told.take(), [pressed()]);
        }
    }
}

#[gpui::test]
fn a_shortcut_taken_from_the_old_frame_does_not_flush_an_editor(cx: &mut TestAppContext) {
    for seal in ["", "draft"] {
        let (page, told, cx) = show(cx, tree(from_wire(seal).shortcut("Ctrl+Enter")));
        cx.wait(600);
        typed(cx);
        cx.update(|window, cx| {
            let key = Keystroke::parse_with_os("secondary-enter", cx.platform_info().os).unwrap();
            page.update(cx, |page, cx| {
                page.set_read(false, cx);
                page.set_read(true, cx);
            });
            window.dispatch_keystroke(key.clone(), cx);
            window.dispatch_event(KeyUpEvent { keystroke: key }.to_platform_input(), cx);
            assert!(told.take().is_empty());
        });
        cx.redraw();
        assert!(told.take().is_empty());
        cx.wait(600);
        cx.keys("secondary-enter");
        assert_eq!(told.take(), [act("typed", "abc"), sent(seal)]);
    }
}

#[gpui::test]
fn a_held_shortcut_does_not_rearm_the_question_or_send_the_pending_input(cx: &mut TestAppContext) {
    for seal in ["", "draft"] {
        let (page, told, cx) = show(cx, tree(save(seal).shortcut("Ctrl+Enter").confirm("确认")));
        cx.wait(600);
        cx.simulate_keystrokes("secondary-enter");
        cx.need(Role::Button, "确认");
        revoke(&page, cx);
        cx.wait(600);
        let key = cx.update(|_, cx| Keystroke::parse_with_os("secondary-enter", cx.platform_info().os).unwrap());
        cx.simulate_event(KeyDownEvent { keystroke: key.clone(), is_held: true, prefer_character_input: false });
        cx.simulate_event(KeyUpEvent { keystroke: key });
        cx.need(Role::Button, "允许");
        assert!(told.take().is_empty());
        cx.keys("secondary-enter");
        cx.need(Role::Button, "确认");
        assert!(told.take().is_empty());
        cx.wait(300);
        typed(cx);
        cx.keys("secondary-enter");
        assert_eq!(told.take(), [act("typed", "abc"), sent(seal)]);
        cx.wait(400);
        assert!(told.take().is_empty());
    }
}

#[gpui::test]
fn ordinary_details_rejection_and_multi_select_are_independent_of_reading(cx: &mut TestAppContext) {
    let body = column([
        Node::from(save("")),
        button("拒绝").confirm("确认拒绝").on("deny").into(),
        button("普通详情").seals("detail").on("details").into(),
        choice("范围", [Opt::new("a", "甲"), Opt::new("b", "乙")]).multiple().pick("a").on("pick").into(),
    ]);
    let (page, told, cx) = show(cx, body);
    cx.press(Role::Button, "拒绝");
    page.update(cx, |page, cx| page.set_read(false, cx));
    cx.wait(600);
    cx.press(Role::Button, "允许");
    assert!(told.take().is_empty());
    cx.press(Role::Button, "确认拒绝");
    cx.press(Role::Button, "普通详情");
    cx.press(Role::CheckBox, "乙");
    assert_eq!(told.take(), [
        json!({ "action": "\"deny\"" }),
        json!({ "act": { "action": "\"details\"" }, "seal": "detail" }),
        act("pick", json!(["a", "b"])),
    ]);
}
