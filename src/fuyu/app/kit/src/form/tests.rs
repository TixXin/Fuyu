use std::{cell::RefCell, rc::Rc};

use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::{Opt, input::Limits, testing::{Log, Seen, show}};

fn spec() -> FormSpec {
    let tones = vec![Opt::new("bell", "铃声"), Opt::new("wood", "木鱼")];
    let limits = Limits { min: 1.0, max: 60.0, step: 1.0 };
    FormSpec {
        name: "计时设置".into(),
        search: true,
        sections: vec![
            Section {
                title: "提醒".into(),
                hint: "到点时怎么叫你".into(),
                fields: vec![
                    Field::new("sound", "响一声", Control::Toggle(true)).default(Value::Flag(true)),
                    Field::new("tone", "声音", Control::Choice { options: tones, value: "bell".into(), cards: false }).default(Value::Text("bell".into())),
                    Field::new("again", "再响一次", Control::Toggle(false)).blocked("先打开「响一声」"),
                ],
            },
            Section {
                title: "时长".into(),
                hint: SharedString::default(),
                fields: vec![
                    Field::new("length", "默认分钟", Control::Number { value: 25.0, limits }).default(Value::Number(25.0)).newly(),
                    Field::new("names", "常用", Control::Items { items: vec!["茶".into(), "饭".into()], most: 3, placeholder: SharedString::default() }),
                    Field::new("clear", "记录", Control::Button { label: "清掉".into(), tone: Tone::Danger, confirm: Some("真的清掉？".into()) }),
                ],
            },
        ],
    }
}

fn form(cx: &mut TestAppContext) -> (Entity<Form>, Log<FormEvent>, &mut VisualTestContext) {
    let log = Log::default();
    let given = log.clone();
    let made = Rc::new(RefCell::new(None));
    let kept = Rc::clone(&made);
    let cx = show(cx, move |_, cx| {
        let form = kept
            .borrow_mut()
            .get_or_insert_with(|| {
                let form = cx.new(|cx| Form::new(spec(), cx));
                let log = given.clone();
                cx.subscribe(&form, move |_, event: &FormEvent, _| log.add(event.clone())).detach();
                form
            })
            .clone();
        div().child(form)
    });
    cx.simulate_resize(gpui::size(gpui::px(420.0), gpui::px(900.0)));
    cx.run_until_parked();
    let form = made.borrow().clone().expect("the form was drawn");
    (form, log, cx)
}

fn change(key: &str, value: Value) -> FormEvent {
    FormEvent::Change { key: key.to_owned().into(), value }
}

#[test]
fn a_search_looks_at_titles_help_and_options() {
    let sections = spec().sections;
    assert_eq!(found(&sections, ""), [(0, vec![0, 1, 2]), (1, vec![0, 1, 2])]);
    assert_eq!(found(&sections, "木鱼"), [(0, vec![1])]);
    assert_eq!(found(&sections, "时长 分钟"), [(1, vec![0])]);
    assert!(found(&sections, "没有的").is_empty());
}

#[gpui::test]
fn a_change_is_told_and_can_be_put_back(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    assert!(cx.node(Role::Button, "恢复默认 响一声").is_none());
    cx.press(Role::Switch, "响一声");
    assert_eq!(log.take(), [change("sound", Value::Flag(false))]);
    cx.need(Role::Image, "改过");
    cx.press(Role::Button, "恢复默认 响一声");
    assert_eq!(log.take(), [change("sound", Value::Flag(true))]);
    cx.press(Role::RadioButton, "木鱼");
    assert_eq!(log.take(), [change("tone", Value::Text("wood".into()))]);
    assert_eq!(cx.update(|_, cx| form.read(cx).value("tone")), Some(Value::Text("wood".into())));
}

#[gpui::test]
fn a_number_is_put_back_in_the_box_too(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Button, "加 默认分钟");
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(26.0))]);
    cx.press(Role::Button, "恢复默认 默认分钟");
    assert_eq!(log.take(), [change("length", Value::Number(25.0))]);
    assert!(cx.nodes().iter().any(|node| node.role() == Role::TextInput && node.value() == Some("25")));
}

#[gpui::test]
fn a_blocked_field_says_why_and_stays(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Switch, "再响一次");
    assert!(log.take().is_empty());
    assert!(cx.need(Role::Switch, "再响一次").is_disabled());
}

#[gpui::test]
fn a_short_list_is_reordered_shortened_and_added_to(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let many = |items: &[&'static str]| change("names", Value::Many(items.iter().map(|item| SharedString::from(*item)).collect()));
    cx.press(Role::Button, "下移 茶");
    assert_eq!(log.take(), [many(&["饭", "茶"])]);
    cx.press(Role::Button, "删除 饭");
    assert_eq!(log.take(), [many(&["茶"])]);
    let add = cx.update(|_, cx| form.read(cx).inputs[&SharedString::from("names")].0.clone().read(cx).text(cx));
    assert_eq!(add, "");
    cx.press(Role::TextInput, "添加 常用");
    cx.simulate_input("面");
    cx.keys("enter");
    assert_eq!(log.take(), [many(&["茶", "面"])]);
    cx.simulate_input("面");
    cx.keys("enter");
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_button_in_the_form_asks_first(cx: &mut TestAppContext) {
    let (_, log, cx) = form(cx);
    cx.press(Role::Button, "清掉");
    cx.wait(300);
    cx.press(Role::Button, "真的清掉？");
    assert_eq!(log.take(), [FormEvent::Press("clear".into())]);
}

#[gpui::test]
fn searching_hides_the_rest(cx: &mut TestAppContext) {
    let (_, _, cx) = form(cx);
    cx.press(Role::TextInput, "搜索");
    cx.simulate_input("木鱼");
    assert!(cx.node(Role::Switch, "响一声").is_none());
    cx.need(Role::RadioGroup, "声音");
}

#[gpui::test]
fn a_slider_on_a_live_number_tells_its_moves_and_can_be_put_back(cx: &mut TestAppContext) {
    let (moved, changed) = (Log::default(), Log::default());
    let (tell_moved, tell_changed) = (moved.clone(), changed.clone());
    let kept = RefCell::new(None);
    let live: Rc<RefCell<Option<Entity<crate::Live>>>> = Rc::default();
    let given = Rc::clone(&live);
    let cx = show(cx, move |_, cx| {
        let mut kept = kept.borrow_mut();
        let form = kept.get_or_insert_with(|| {
            let number = cx.new(|_| crate::Live::number(40.0));
            *given.borrow_mut() = Some(number.clone());
            let control = Control::Slider { value: 0.0, limits: Limits { min: 0.0, max: 100.0, step: 10.0 }, unit: "%".into(), bound: Some(number) };
            let fields = vec![Field::new("volume", "音量", control).default(Value::Number(40.0))];
            let form = cx.new(|cx| Form::new(FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }, cx));
            let (moved, changed) = (tell_moved.clone(), tell_changed.clone());
            cx.subscribe(&form, move |_, event: &FormMoved, _| moved.add(event.value)).detach();
            cx.subscribe(&form, move |_, event: &FormEvent, _| changed.add(event.clone())).detach();
            form
        });
        div().child(form.clone())
    });
    assert!(cx.node(Role::Button, "恢复默认 音量").is_none());
    cx.keys("tab right");
    cx.wait(300);
    assert_eq!(moved.take(), [50.0]);
    assert_eq!(changed.take(), [change("volume", Value::Number(50.0))]);
    let live = live.borrow().clone().expect("the number was made");
    cx.update(|_, cx| live.update(cx, |live, cx| {
        live.value = Some(70.0);
        cx.notify();
    }));
    cx.redraw();
    cx.press(Role::Button, "恢复默认 音量");
    assert_eq!(changed.take(), [change("volume", Value::Number(40.0))]);
}

fn keyed(cx: &mut TestAppContext) -> (Entity<Form>, Log<FormEvent>, Log<FormListening>, &mut VisualTestContext) {
    let (form, log, cx) = form(cx);
    let heard = Log::default();
    let given = heard.clone();
    cx.update(|window, cx| {
        cx.subscribe(&form, move |_, event: &FormListening, _| given.add(event.clone())).detach();
        form.update(cx, |form, cx| form.respec(keys("Ctrl+K", ""), window, cx));
    });
    cx.run_until_parked();
    (form, log, heard, cx)
}

fn keys(value: &'static str, trouble: &'static str) -> FormSpec {
    let fields = vec![Field::new("open", "打开", Control::Shortcut { value: value.into(), trouble: trouble.into() }), Field::new("note", "备注", Control::Long { value: "一".into(), placeholder: "".into(), lines: 4 })];
    FormSpec { sections: vec![Section { fields, ..Section::default() }], ..FormSpec::default() }
}

#[test]
fn only_real_shortcuts_are_caught() {
    use catch::{Caught, caught};
    let press = |keys: &'static str| caught(&gpui::Keystroke::parse(keys).expect("keys"));
    let wanted = |keys: &str| Caught::Keys(keys.into());
    assert_eq!(press("alt-shift-v"), wanted("Alt+Shift+V"));
    assert_eq!(press("alt-pageup"), wanted("Alt+PageUp"));
    assert_eq!(press("f5"), wanted("F5"));
    assert_eq!(press("alt-right"), wanted("Alt+Right"));
    assert_eq!([press("a"), press("shift-a"), press("enter"), press("f")], [Caught::NeedsMore, Caught::NeedsMore, Caught::NeedsMore, Caught::NeedsMore]);
    assert_eq!(press("alt-;"), Caught::NotThis);
    assert_eq!([press("escape"), press("tab"), press("backspace")], [Caught::Leave, Caught::Leave, Caught::Clear]);
}

#[gpui::test]
fn a_shortcut_is_set_by_pressing_it(cx: &mut TestAppContext) {
    let (_, log, heard, cx) = keyed(cx);
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.need(Role::Button, "打开, 按下新的快捷键");
    cx.keys("a");
    assert!(log.take().is_empty());
    cx.need(Role::Button, "打开, 按下新的快捷键");
    cx.keys("alt-j");
    assert_eq!(log.take(), [change("open", Value::Text("Alt+J".into()))]);
    assert_eq!(heard.take(), [FormListening { key: "open".into(), on: true }, FormListening { key: "open".into(), on: false }]);
    cx.keys("alt-m");
    assert!(log.take().is_empty());
    cx.press(Role::Button, "清空 打开");
    assert_eq!(log.take(), [change("open", Value::Text("".into()))]);
    cx.need(Role::Button, "打开, 没有设");
}

#[gpui::test]
fn it_stops_listening_when_left_or_told(cx: &mut TestAppContext) {
    let (form, log, heard, cx) = keyed(cx);
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.keys("escape");
    cx.need(Role::Button, "打开, Ctrl+K");
    cx.press(Role::Button, "打开, Ctrl+K");
    cx.update(|window, cx| form.update(cx, |form, cx| form.respec(keys("Win+J", "被占了"), window, cx)));
    cx.need(Role::Button, "打开, Win+J");
    assert_eq!(heard.take().iter().map(|event| event.on).collect::<Vec<_>>(), [true, false, true, false]);
    assert!(log.take().is_empty());
}

#[gpui::test]
fn a_long_text_is_told_once_it_rests(cx: &mut TestAppContext) {
    let (_, log, _, cx) = keyed(cx);
    cx.press(Role::MultilineTextInput, "备注");
    cx.simulate_input("二");
    cx.wait(2_000);
    let told = log.take();
    assert!(matches!(told.as_slice(), [FormEvent::Change { key, value: Value::Text(text) }] if key == "note" && text.contains('二')), "{told:?}");
}

#[gpui::test]
fn words_not_yet_told_are_known_at_once(cx: &mut TestAppContext) {
    let (form, log, cx) = form(cx);
    let typed = Log::default();
    let given = typed.clone();
    cx.update(|_, cx| cx.subscribe(&form, move |_, event: &FormTyped, _| given.add((event.key.clone(), event.value.clone()))).detach());
    cx.press(Role::Button, "加 默认分钟");
    let told = |value: Option<f64>| (SharedString::from("length"), value.map(Value::Number));
    assert_eq!(typed.take(), [told(Some(26.0))]);
    assert!(log.take().is_empty());
    cx.wait(400);
    assert_eq!(log.take(), [change("length", Value::Number(26.0))]);
    assert_eq!(typed.take(), [told(None)]);
}
