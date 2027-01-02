use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::{editing::Paste, hold_while_pasting, testing::{Log, Seen, show}};

fn field(cx: &mut TestAppContext, spec: InputSpec) -> (Entity<Input>, Log<InputSent>, &mut VisualTestContext) {
    let made: Rc<RefCell<Option<Entity<Input>>>> = Rc::default();
    let given = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let input = given.borrow_mut().get_or_insert_with(|| cx.new(|cx| Input::new(spec.clone(), window, cx))).clone();
        div().child(input)
    });
    let input = made.borrow().clone().expect("the input was drawn");
    let log = Log::default();
    let given = log.clone();
    cx.update(|_, cx| cx.subscribe(&input, move |_, sent: &InputSent, _| given.add(sent.clone())).detach());
    cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    cx.run_until_parked();
    (input, log, cx)
}

fn text(words: &str) -> InputSent {
    InputSent::Text(words.to_owned().into())
}

#[test]
fn times_are_read_the_ways_people_write_them() {
    for (written, minutes) in [("8:30", Some(510)), ("08：30", Some(510)), ("830", Some(510)), ("2359", Some(1439)), ("24:00", None), ("8:3", None), ("abc", None), ("", None), ("12:60", None), ("早上", None)] {
        assert_eq!(super::words::minutes(written), minutes, "{written}");
    }
}

#[test]
fn numbers_are_checked_and_tidied() {
    let limits = Limits { min: 0.0, max: 100.0, step: 0.1 };
    let tidy = |text| InputKind::Number.tidy(text, &limits);
    assert_eq!(tidy(" ４２ ").as_deref(), Ok("42"));
    assert_eq!(tidy("1.50").as_deref(), Ok("1.5"));
    assert_eq!(tidy("").as_deref(), Ok(""));
    assert_eq!(tidy("x"), Err(Word::NotNumber));
    assert_eq!(tidy("-1"), Err(Word::TooSmall));
    assert_eq!(tidy("101"), Err(Word::TooBig));
    assert_eq!(InputKind::Number.stepped("0.2", &limits, 1.0).as_deref(), Some("0.3"));
    assert_eq!(InputKind::Number.stepped("100", &limits, 1.0).as_deref(), Some("100"));
    assert_eq!(InputKind::Time.stepped("00:00", &limits, -1.0).as_deref(), Some("23:59"));
}

#[test]
fn the_past_can_be_walked_there_and_back() {
    let mut past = Past::default();
    past.add("one");
    past.add("two");
    past.add("two");
    assert_eq!(past.older("draft").as_deref(), Some("two"));
    assert_eq!(past.older("two").as_deref(), Some("one"));
    assert_eq!(past.older("one"), None);
    assert_eq!(past.newer().as_deref(), Some("two"));
    assert_eq!(past.newer().as_deref(), Some("draft"));
    assert_eq!(past.newer(), None);
}

#[gpui::test]
fn text_is_handed_over_once_typing_rests(cx: &mut TestAppContext) {
    let (_, log, cx) = field(cx, InputSpec { name: "名字".into(), ..InputSpec::default() });
    cx.simulate_input("a");
    cx.wait(200);
    cx.simulate_input("b");
    cx.wait(200);
    assert!(log.take().is_empty());
    cx.wait(150);
    assert_eq!(log.take(), [text("ab")]);
    cx.keys("enter");
    assert_eq!(log.take(), [InputSent::Entered("ab".into())]);
}

#[gpui::test]
fn enter_is_heard_once_after_the_look_is_put_on_again(cx: &mut TestAppContext) {
    let (_, log, cx) = field(cx, InputSpec { name: "名字".into(), send: SendWhen::Enter, ..InputSpec::default() });
    cx.update(|_, cx| crate::install(crate::Theme::new(&crate::Spec::default()), cx));
    cx.simulate_input("a");
    cx.keys("enter");
    assert_eq!(log.take(), [InputSent::Entered("a".into())]);
}

#[gpui::test]
fn a_search_hands_over_every_letter_and_a_command_only_on_enter(cx: &mut TestAppContext) {
    let (_, log, cx) = field(cx, InputSpec { name: "搜索".into(), send: SendWhen::Every, ..InputSpec::default() });
    cx.simulate_input("ab");
    assert_eq!(log.take(), [text("a"), text("ab")]);
}

#[gpui::test]
fn escape_empties_a_search_before_it_reaches_what_is_around_it(cx: &mut TestAppContext) {
    let out: Log<&str> = Log::default();
    for (send, escape_leaves, left, first) in [(SendWhen::Every, false, "", vec![]), (SendWhen::Every, true, "ab", vec!["out"]), (SendWhen::Pause, false, "ab", vec!["out"])] {
        let made: Rc<RefCell<Option<Entity<Input>>>> = Rc::default();
        let (given, told) = (Rc::clone(&made), out.clone());
        let cx = show(cx, move |window, cx| {
            let spec = InputSpec { name: "搜索".into(), send, escape_leaves, ..InputSpec::default() };
            let input = given.borrow_mut().get_or_insert_with(|| cx.new(|cx| Input::new(spec, window, cx))).clone();
            let told = told.clone();
            div()
                .on_key_down(move |event, _, _| {
                    if event.keystroke.key == "escape" {
                        told.add("out");
                    }
                })
                .child(input)
        });
        let input = made.borrow().clone().expect("the input was drawn");
        cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
        cx.run_until_parked();
        cx.simulate_input("ab");
        cx.keys("escape");
        assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), left);
        assert_eq!(out.take(), first);
        cx.keys("escape");
        assert_eq!(out.take(), ["out"]);
    }
}

#[gpui::test]
fn enter_only_means_enter_only(cx: &mut TestAppContext) {
    let (input, log, cx) = field(cx, InputSpec { name: "命令".into(), send: SendWhen::Enter, history: true, ..InputSpec::default() });
    cx.simulate_input("go");
    cx.wait(1000);
    assert!(log.take().is_empty());
    cx.keys("enter");
    assert_eq!(log.take(), [InputSent::Entered("go".into())]);
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_text("", window, cx)));
    cx.keys("up");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "go");
    cx.keys("down");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "");
}

#[gpui::test]
fn a_wrong_number_is_said_and_not_handed_over(cx: &mut TestAppContext) {
    let (input, log, cx) = field(cx, InputSpec { name: "分钟".into(), kind: InputKind::Number, limits: Limits { min: 1.0, max: 60.0, step: 5.0 }, ..InputSpec::default() });
    cx.simulate_input("99");
    cx.wait(400);
    assert!(log.take().is_empty());
    cx.need(Role::Alert, "太大了");
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_text("10", window, cx)));
    cx.keys("up");
    cx.wait(400);
    assert_eq!(log.take(), [text("15")]);
    cx.press(Role::Button, "减 分钟");
    cx.wait(400);
    assert_eq!(log.take(), [text("10")]);
}

#[gpui::test]
fn a_password_is_never_read_out(cx: &mut TestAppContext) {
    let (_, _, cx) = field(cx, InputSpec { name: "口令".into(), kind: InputKind::Password, ..InputSpec::default() });
    cx.simulate_input("hunter2");
    assert!(cx.nodes().iter().all(|node| !node.value().is_some_and(|value| value.contains("hunter"))));
    cx.simulate_capslock_change(true);
    cx.need(Role::Status, "大写锁定开着");
    cx.press(Role::Button, "显示密码");
    cx.need(Role::Button, "隐藏密码");
}

#[gpui::test]
fn tab_leaves_the_field_instead_of_typing_a_tab(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "分钟".into(), kind: InputKind::Number, ..InputSpec::default() });
    cx.keys("tab");
    assert!(!cx.update(|window, cx| input.focus_handle(cx).is_focused(window)));
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "");
}

#[gpui::test]
fn no_more_letters_fit_than_allowed(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "短".into(), max_chars: 3, ..InputSpec::default() });
    cx.simulate_input("一二三四");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "一二三");
}

#[gpui::test]
fn the_longest_text_can_be_changed_later(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "名字".into(), max_chars: 2, ..InputSpec::default() });
    cx.simulate_input("abc");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "ab");
    cx.update(|window, cx| input.update(cx, |input, cx| input.respec(InputSpec { name: "名字".into(), max_chars: 4, ..InputSpec::default() }, window, cx)));
    cx.simulate_input("cde");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "abcd");
}

#[gpui::test]
fn a_shortcut_waits_until_the_word_is_composed(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let pressed = Log::default();
    let given = pressed.clone();
    let made: Rc<RefCell<Option<Entity<Input>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let log = given.clone();
        let input = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Input::new(InputSpec { name: "问".into(), ..InputSpec::default() }, window, cx))).clone();
        div().child(input).child(Button::new("send", "发送").shortcut("Ctrl+Enter").on_press(move |_, _| log.add(())))
    });
    let input = made.borrow().clone().expect("the input was drawn");
    cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    let state = cx.update(|_, cx| input.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni'hao", None, window, cx)));
    cx.keys("secondary-enter");
    assert!(pressed.take().is_empty());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你好", window, cx)));
    cx.keys("secondary-enter");
    assert_eq!(pressed.take().len(), 1);
}

#[gpui::test]
fn arrows_stay_in_a_box_with_words(cx: &mut TestAppContext) {
    let log = Log::<String>::default();
    let given = log.clone();
    let made: Rc<RefCell<Option<Entity<Input>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let input = kept.borrow_mut().get_or_insert_with(|| cx.new(|cx| Input::new(InputSpec { name: "词".into(), autofocus: true, ..InputSpec::default() }, window, cx))).clone();
        let log = given.clone();
        div().on_key_down(move |event, _, _| log.add(event.keystroke.key.clone())).child(input)
    });
    for key in ["left", "right", "up"] {
        cx.keys(key);
    }
    assert_eq!(log.take(), ["left", "right", "up"]);
    cx.simulate_input("好");
    log.take();
    for key in ["right", "left", "left", "up"] {
        cx.keys(key);
    }
    assert!(log.take().is_empty());
    let passed_on = if cfg!(target_os = "macos") { "up" } else { "left" };
    cx.keys(if cfg!(target_os = "macos") { "alt-up" } else { "alt-left" });
    assert_eq!(log.take(), [passed_on]);
}

#[gpui::test]
fn a_blocked_one_says_so_and_a_password_stays_hidden(cx: &mut TestAppContext) {
    let blocked = |kind| InputSpec { name: "名字".into(), value: "茶".into(), kind, disabled: true, ..InputSpec::default() };
    let (input, _, cx) = field(cx, blocked(InputKind::Text));
    let node = cx.need(Role::TextInput, "名字");
    assert!(node.is_disabled());
    assert_eq!(node.value(), Some("茶"));
    cx.update(|window, cx| input.update(cx, |input, cx| input.respec(InputSpec { disabled: false, ..blocked(InputKind::Text) }, window, cx)));
    assert!(!cx.need(Role::TextInput, "名字").is_disabled());
    cx.update(|window, cx| input.update(cx, |input, cx| input.respec(blocked(InputKind::Password), window, cx)));
    let node = cx.need(Role::PasswordInput, "名字");
    assert!(node.is_disabled());
    assert_eq!(node.value(), None);
}

#[gpui::test]
fn a_paste_from_the_menu_holds_the_clipboard_too_and_there_is_none_without_a_field(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "名字".into(), ..InputSpec::default() });
    let log = Log::default();
    let held = log.clone();
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("浮屿".into()));
        let take = move || {
            held.add("held");
            Some(())
        };
        hold_while_pasting(take, cx);
    });
    cx.dispatch_action(Paste);
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "浮屿");
    assert_eq!(log.take(), ["held"]);
    assert!(cx.update(|window, cx| window.is_action_available(&Paste, cx)));
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| window.is_action_available(&Paste, cx)));
    cx.dispatch_action(Paste);
    cx.simulate_keystrokes("secondary-v");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn nothing_goes_out_while_a_word_is_composed(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    for send in [SendWhen::Every, SendWhen::Pause] {
        let (input, log, cx) = field(cx, InputSpec { name: "搜".into(), send, ..InputSpec::default() });
        let state = cx.update(|_, cx| input.read(cx).state.clone());
        for part in ["n", "ni", "ni'hao"] {
            cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, part, None, window, cx)));
            cx.wait(400);
        }
        assert_eq!(cx.update(|_, cx| input.read(cx).settled(cx)), None);
        cx.update(|window, cx| input.update(cx, |input, cx| input.enter(window, cx)));
        assert!(log.take().is_empty());
        cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你好", window, cx)));
        cx.wait(400);
        assert_eq!(cx.update(|_, cx| input.read(cx).settled(cx)), Some("你好".into()));
        assert_eq!(log.take(), [InputSent::Text("你好".into())]);
    }
}

#[gpui::test]
fn a_sentence_from_the_past_can_be_changed_without_losing_it(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "问".into(), history: true, ..InputSpec::default() });
    cx.simulate_input("一");
    cx.keys("enter up");
    cx.simulate_input("二");
    cx.keys("down");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "一二");
    cx.keys("up up down down");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "一二");
}

#[gpui::test]
fn letters_before_a_word_that_was_given_up_are_still_told(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (input, log, cx) = field(cx, InputSpec { name: "问".into(), ..InputSpec::default() });
    cx.simulate_input("abc");
    let state = cx.update(|_, cx| input.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    cx.wait(2_000);
    assert!(log.take().is_empty());
    cx.update(|window, cx| {
        state.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "", None, window, cx);
            state.unmark_text(window, cx);
        });
    });
    cx.wait(1_000);
    assert_eq!(log.take(), [text("abc")]);
}

#[gpui::test]
fn a_text_longer_than_allowed_can_be_made_shorter(cx: &mut TestAppContext) {
    let (input, _, cx) = field(cx, InputSpec { name: "短".into(), value: "12345".into(), max_chars: 3, ..InputSpec::default() });
    cx.keys("end backspace");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "1234");
    cx.simulate_input("6");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "1234");
}

#[gpui::test]
fn blur_before_the_ime_finishes_does_not_send_a_draft(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (editor, log, cx) = field(cx, InputSpec { send: SendWhen::Every, ..InputSpec::default() });
    let state = cx.update(|_, cx| editor.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    cx.update(|window, cx| editor.update(cx, |editor, cx| editor.hear(&InputEvent::Blur, window, cx)));
    assert!(log.take().is_empty());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_text_in_range(None, "你", window, cx)));
    cx.run_until_parked();
    assert_eq!(log.take(), [InputSent::Text("你".into())]);
}

#[gpui::test]
fn an_old_pause_cannot_send_after_the_rules_change(cx: &mut TestAppContext) {
    for disabled in [false, true] {
        let (editor, log, cx) = field(cx, InputSpec::default());
        cx.simulate_input("a");
        let send = if disabled { SendWhen::Pause } else { SendWhen::Enter };
        cx.update(|window, cx| editor.update(cx, |editor, cx| editor.respec(InputSpec { send, disabled, ..InputSpec::default() }, window, cx)));
        cx.wait(500);
        assert!(log.take().is_empty());
        if !disabled {
            cx.keys("enter");
            assert_eq!(log.take(), [InputSent::Entered("a".into())]);
        }
    }
}

#[gpui::test]
fn undo_passes_to_the_page_only_from_a_clean_empty_box(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let undone = Log::default();
    let given = undone.clone();
    let made: Rc<RefCell<Option<Entity<Input>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let cx = show(cx, move |window, cx| {
        let log = given.clone();
        let input = kept.borrow_mut().get_or_insert_with(|| {
            cx.new(|cx| Input::new(InputSpec { name: "名单".into(), send: SendWhen::Enter, ..InputSpec::default() }, window, cx))
        }).clone();
        div().child(input).child(Button::undo("undo", "撤销", "Ctrl+Z").on_press(move |_, _| log.add(())))
    });
    let input = made.borrow().clone().expect("the input was drawn");
    cx.update(|window, cx| input.update(cx, |input, cx| input.focus(window, cx)));
    cx.run_until_parked();
    assert!(cx.update(|window, cx| undo_passes_to_page(window, cx)));
    cx.keys("secondary-z");
    assert_eq!(undone.take().len(), 1);

    cx.simulate_input("app-a");
    assert!(!cx.update(|window, cx| undo_passes_to_page(window, cx)));
    cx.keys("secondary-z");
    assert!(undone.take().is_empty());

    cx.update(|window, cx| input.update(cx, |input, cx| input.set_text("", window, cx)));
    cx.run_until_parked();
    assert!(cx.update(|window, cx| undo_passes_to_page(window, cx)));
    cx.keys("secondary-z");
    assert_eq!(undone.take().len(), 1);

    cx.simulate_input("x");
    cx.keys("backspace");
    assert_eq!(cx.update(|_, cx| input.read(cx).text(cx)), "");
    assert!(!cx.update(|window, cx| undo_passes_to_page(window, cx)));
    cx.keys("secondary-z");
    assert!(undone.take().is_empty());

    cx.update(|window, cx| input.update(cx, |input, cx| input.set_text("", window, cx)));
    let state = cx.update(|_, cx| input.read(cx).state.clone());
    cx.update(|window, cx| state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, "ni", None, window, cx)));
    assert!(!cx.update(|window, cx| undo_passes_to_page(window, cx)));
    cx.keys("secondary-z");
    assert!(undone.take().is_empty());
}
