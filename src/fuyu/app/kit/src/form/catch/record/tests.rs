use gpui::{AppContext, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Role, TestAppContext, VisualTestContext};

use crate::{
    form::{Control, Field, Form, FormEvent, FormListening, FormReset, FormSpec, Section, Value},
    testing::{Log, Seen, show},
};

const RUST: &str = "rust.tools/open";
const NODE: &str = "node.tools/open";
const OTHER: &str = "legacy/open";

#[derive(Debug, PartialEq)]
enum Sent {
    Listening(FormListening),
    Edit(FormEvent),
    Reset(FormReset),
}

fn listening(key: &str, on: bool) -> Sent {
    Sent::Listening(FormListening { key: key.to_owned().into(), on })
}

fn edit(key: &str, text: &str) -> Sent {
    Sent::Edit(FormEvent::Change { key: key.to_owned().into(), value: Value::Text(text.to_owned().into()) })
}

fn spec() -> FormSpec {
    let row = |key: &'static str, name: &'static str| {
        Field::new(key, name, Control::Shortcut { value: "F7".into(), trouble: "".into() }).default(Value::Text("F7".into()))
    };
    let fields = vec![row(RUST, "甲"), row(NODE, "乙"), row(OTHER, "丙")];
    FormSpec { name: "命令".into(), sections: vec![Section { fields, ..Section::default() }], search: false }
}

fn form(cx: &mut TestAppContext) -> (Entity<Form>, Log<Sent>, &mut VisualTestContext) {
    let log = Log::default();
    let form = cx.update(|cx| {
        let form = cx.new(|cx| Form::new(spec(), cx));
        form.update(cx, |form, cx| form.set_reset_keys([(RUST.into(), false), (NODE.into(), true)], cx));
        let heard = log.clone();
        cx.subscribe(&form, move |_, event: &FormListening, _| heard.add(Sent::Listening(event.clone()))).detach();
        let edited = log.clone();
        cx.subscribe(&form, move |_, event: &FormEvent, _| edited.add(Sent::Edit(event.clone()))).detach();
        let reset = log.clone();
        cx.subscribe(&form, move |_, event: &FormReset, _| reset.add(Sent::Reset(event.clone()))).detach();
        form
    });
    let shown = form.clone();
    (form, log, show(cx, move |_, _| shown.clone()))
}

#[gpui::test]
fn only_registered_shortcuts_report_an_explicit_same_key(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    for (label, key) in [("甲, F7", RUST), ("乙, F7", NODE)] {
        cx.press(Role::Button, label);
        cx.keys("f7");
        assert_eq!(log.take(), [listening(key, true), edit(key, "F7"), listening(key, false)]);
    }
    cx.press(Role::Button, "丙, F7");
    cx.keys("f7");
    assert_eq!(log.take(), [listening(OTHER, true), listening(OTHER, false)]);
    cx.press(Role::Button, "丙, F7");
    cx.keys("alt-right");
    assert_eq!(log.take(), [listening(OTHER, true), listening(OTHER, false), edit(OTHER, "Alt+Right")]);
}

#[gpui::test]
fn clearing_is_an_explicit_empty_value_and_only_the_arrow_resets(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Button, "恢复默认 乙");
    assert_eq!(log.take(), [Sent::Reset(FormReset { key: NODE.into() })]);
    cx.press(Role::Button, "清空 甲");
    assert_eq!(log.take(), [edit(RUST, "")]);
    for key in ["delete", "backspace"] {
        cx.press(Role::Button, "甲, 未设置");
        cx.keys(key);
        assert_eq!(log.take(), [listening(RUST, true), edit(RUST, ""), listening(RUST, false)]);
    }
}

#[gpui::test]
fn replacing_a_form_or_disabling_a_field_ends_the_original_capture(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let mut renamed = spec();
    renamed.name = "下一张表".into();
    let mut disabled = renamed.clone();
    disabled.sections[0].fields[0].blocked = "暂停".into();
    for next in [renamed, disabled] {
        cx.press(Role::Button, "甲, F7");
        cx.update(|window, cx| form.update(cx, |form, cx| {
            form.respec(next, window, cx);
            form.set_reset_keys([(RUST.into(), false)], cx);
        }));
        cx.redraw();
        cx.keys("f9");
        assert_eq!(log.take(), [listening(RUST, true), listening(RUST, false)]);
    }
}

#[gpui::test]
fn a_repeat_cannot_complete_the_next_capture(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    let keystroke = Keystroke::parse("f7").unwrap();
    cx.press(Role::Button, "甲, F7");
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.press(Role::Button, "乙, F7");
    cx.wait(1_500);
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: true, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
    assert_eq!(log.take(), [listening(RUST, true), edit(RUST, "F7"), listening(RUST, false), listening(NODE, true)]);
    cx.keys("f7");
    assert_eq!(log.take(), [edit(NODE, "F7"), listening(NODE, false)]);
}

#[gpui::test]
fn releasing_after_canceling_a_second_capture_allows_a_fresh_press(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    let keystroke = Keystroke::parse("f9").unwrap();
    cx.press(Role::Button, "甲, F7");
    cx.simulate_event(KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false });
    cx.press(Role::Button, "乙, F7");
    cx.keys("escape");
    cx.simulate_event(KeyUpEvent { keystroke });
    cx.run_until_parked();
    assert_eq!(log.take(), [listening(RUST, true), edit(RUST, "F9"), listening(RUST, false), listening(NODE, true), listening(NODE, false)]);
    cx.press(Role::Button, "乙, F7");
    cx.keys("f9");
    assert_eq!(log.take(), [listening(NODE, true), edit(NODE, "F9"), listening(NODE, false)]);
}

#[gpui::test]
fn refreshing_and_canceling_never_commit_a_shortcut(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    cx.press(Role::Button, "甲, F7");
    cx.update(|window, cx| form.update(cx, |form, cx| {
        form.respec(spec(), window, cx);
        form.set_reset_keys([(RUST.into(), false), (NODE.into(), true)], cx);
    }));
    cx.keys("a shift-tab");
    cx.need(Role::Button, "甲, 按下新的快捷键");
    cx.keys("escape");
    assert_eq!(log.take(), [listening(RUST, true), listening(RUST, false)]);
    cx.press(Role::Button, "乙, F7");
    cx.keys("tab");
    assert_eq!(log.take(), [listening(NODE, true), listening(NODE, false)]);
}

#[gpui::test]
fn deactivating_window_stops_capture(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.press(Role::Button, "甲, F7");
    assert_eq!(log.take(), [listening(RUST, true)]);
    cx.deactivate_window();
    cx.run_until_parked();
    assert_eq!(log.take(), [listening(RUST, false)]);
}

#[gpui::test]
fn releasing_a_listening_form_clears_the_shortcut_catch(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};
    use gpui::{ParentElement, div};
    use crate::button::Button;
    let kept: Rc<RefCell<Option<Entity<Form>>>> = Rc::new(RefCell::new(Some(cx.update(|cx| cx.new(|cx| Form::new(spec(), cx))))));
    let pressed = Log::default();
    let (slot, fired) = (Rc::clone(&kept), pressed.clone());
    let cx = show(cx, move |_, _| {
        let fired = fired.clone();
        let form = slot.borrow().clone();
        div()
            .children(form)
            .child(Button::new("go", "触发").shortcut("F9").on_press(move |_, _| fired.add(())))
    });
    cx.press(Role::Button, "甲, F7");
    *kept.borrow_mut() = None;
    cx.redraw();
    cx.redraw();
    cx.keys("f9");
    assert_eq!(pressed.take().len(), 1);
}
