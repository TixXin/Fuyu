use app_kit::{
    Lang,
    form::{Control, Form, FormEvent, Value},
};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{
    lock,
    source::{Said, Told},
    window::{has, show_with},
    words,
};
use crate::{Deputy, Facts, Hook, Phone, Target, Word, deputy, pages::PLUGIN_SETTINGS};
use std::sync::Arc;

fn able() -> Deputy {
    Deputy {
        chosen: None,
        lapsed: None,
        able: vec![("@fuyu/phone".into(), words("手机", "Phone"))],
    }
}

#[test]
fn the_row_shows_only_when_someone_could_answer() {
    assert!(deputy::section(&Deputy::default(), &[], &[], Lang::Zh).is_none());
    let section = deputy::section(&able(), &[], &[], Lang::En).unwrap();
    assert_eq!(section.fields.len(), 1);
    let Control::Select { options, value, .. } = &section.fields[0].control else {
        panic!("not a select");
    };
    assert_eq!(value.as_ref(), "");
    let shown: Vec<&str> = options.iter().map(|option| option.label.as_ref()).collect();
    assert_eq!(shown, ["Nobody", "Phone"]);
    let chosen = Deputy {
        chosen: Some("@fuyu/phone".into()),
        ..able()
    };
    let section = deputy::section(&chosen, &[], &[], Lang::Zh).unwrap();
    assert_eq!(section.fields.len(), 2);
    assert!(matches!(section.fields[1].control, Control::Button { .. }));
}

#[gpui::test]
fn a_choice_that_lapsed_is_told_until_it_is_seen(cx: &mut TestAppContext) {
    let lapsed = Deputy {
        lapsed: Some(words("手机", "Phone")),
        ..Deputy::default()
    };
    let section = deputy::section(&lapsed, &[], &[], Lang::Zh).unwrap();
    assert_eq!(section.fields.len(), 2);
    assert_eq!(section.fields[1].title.as_ref(), "「手机」不再替你点「允许」了");
    let (told, form, cx) = show(cx, lapsed, Vec::new());
    form.update(cx, |_, cx| cx.emit(FormEvent::Press(deputy::OFF.into())));
    cx.run_until_parked();
    assert_eq!(told.take(), [Said::Deputy(None)]);
}

fn show(
    cx: &mut TestAppContext,
    deputy: Deputy,
    hooks: Vec<Hook>,
) -> (Arc<Told>, Entity<Form>, &mut VisualTestContext) {
    let facts = Facts {
        deputy,
        hooks,
        ..Facts::default()
    };
    let (told, shown, cx) = show_with(cx, facts, Target::Page(PLUGIN_SETTINGS), 980.0);
    let form = shown.read_with(cx, |shown, _| shown.form.clone());
    (told, form, cx)
}

fn choose(cx: &mut VisualTestContext, form: &Entity<Form>, key: &str, chosen: &str) {
    let value = Value::Text(chosen.to_owned().into());
    let key = key.to_owned().into();
    form.update(cx, |_, cx| cx.emit(FormEvent::Change { key, value }));
    cx.run_until_parked();
}

#[gpui::test]
fn choosing_and_turning_off_reach_the_source(cx: &mut TestAppContext) {
    let (told, form, cx) = show(cx, able(), Vec::new());
    choose(cx, &form, deputy::KEY, "@fuyu/phone");
    assert_eq!(told.take(), [Said::Deputy(Some("@fuyu/phone".into()))]);
    form.update(cx, |_, cx| cx.emit(FormEvent::Press(deputy::OFF.into())));
    cx.run_until_parked();
    assert_eq!(told.take(), [Said::Deputy(None)]);
}

#[gpui::test]
fn a_refused_choice_is_said_and_read_back(cx: &mut TestAppContext) {
    let (told, form, cx) = show(cx, able(), Vec::new());
    *lock(&told.refuses) = true;
    choose(cx, &form, deputy::KEY, "@fuyu/phone");
    assert!(has(cx, "Not saved: disk full"));
    let kept = form.read_with(cx, |form, _| form.value(deputy::KEY));
    assert_eq!(kept, Some(Value::Text("".into())));
}

fn shared(able: usize) -> Hook {
    let all = [("@a/one", "一", "One"), ("@a/two", "二", "Two")];
    Hook {
        agent: "claude".into(),
        taker: Some("@a/one".into()),
        able: all
            .iter()
            .take(able)
            .map(|(id, zh, en)| ((*id).into(), words(zh, en)))
            .collect(),
    }
}

#[test]
fn an_agent_is_asked_about_only_when_two_could_take_it() {
    let none = Deputy::default();
    assert!(deputy::section(&none, &[], &[shared(1)], Lang::En).is_none());
    let section = deputy::section(&none, &[], &[shared(2)], Lang::En).unwrap();
    assert_eq!(section.fields.len(), 1);
    assert_eq!(section.fields[0].key.as_ref(), "hooks:claude");
}

#[gpui::test]
fn choosing_who_takes_an_agent_reaches_the_source(cx: &mut TestAppContext) {
    let (told, form, cx) = show(cx, Deputy::default(), vec![shared(2)]);
    choose(cx, &form, "hooks:claude", "@a/two");
    assert_eq!(told.take(), [Said::Hooks("claude".into(), "@a/two".into())]);
}

fn phone(public: &str, name: &str, may_allow: bool) -> Phone {
    Phone {
        public: public.into(),
        name: name.into(),
        fingerprint: format!("{public}-1111"),
        since: "2026-12-20".into(),
        may_allow,
    }
}

#[test]
fn every_paired_phone_has_its_own_switch_and_two_of_one_name_are_told_apart() {
    let none = Deputy::default();
    let phones = [
        phone("AAAA", "One", false),
        phone("BBBB", "Two", true),
        phone("CCCC", "One", false),
    ];
    let section = deputy::section(&none, &phones, &[], Lang::En).unwrap();
    assert_eq!(section.hint, Word::PhonesHint.shared(Lang::En));
    let on: Vec<bool> = section
        .fields
        .iter()
        .map(|field| matches!(field.control, Control::Toggle(true)))
        .collect();
    assert_eq!(on, [false, true, false]);
    let titles: Vec<&str> = section
        .fields
        .iter()
        .map(|field| field.title.as_ref())
        .collect();
    assert!(titles[0].contains("AAAA") && titles[2].contains("CCCC"));
    assert_eq!(titles[1], "Let Two press Allow");
    assert_eq!(
        section.fields[1].help.as_ref(),
        "Fingerprint BBBB-1111, paired since 2026-12-20"
    );
}

#[gpui::test]
fn letting_a_phone_allow_reaches_the_source_and_nothing_else_does_it(cx: &mut TestAppContext) {
    let facts = Facts {
        phones: vec![phone("AAAA", "One", false)],
        ..Facts::default()
    };
    let (told, shown, cx) = show_with(cx, facts, Target::Page(PLUGIN_SETTINGS), 980.0);
    let form = shown.read_with(cx, |shown, _| shown.form.clone());
    assert_eq!(told.take(), []);
    for on in [true, false] {
        let (key, value) = ("phone-allows:AAAA".into(), Value::Flag(on));
        form.update(cx, |_, cx| cx.emit(FormEvent::Change { key, value }));
        cx.run_until_parked();
        assert_eq!(told.take(), [Said::Phone("AAAA".into(), on)]);
    }
    *lock(&told.refuses) = true;
    let (key, value) = ("phone-allows:AAAA".into(), Value::Flag(true));
    form.update(cx, |_, cx| cx.emit(FormEvent::Change { key, value }));
    cx.run_until_parked();
    let kept = form.read_with(cx, |form, _| form.value("phone-allows:AAAA"));
    assert_eq!(kept, Some(Value::Flag(false)));
}
