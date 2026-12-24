use app_kit::{
    Lang,
    form::{Control, FormEvent, Value},
};
use gpui::TestAppContext;

use super::{Fake, lock, page::show_page, words};
use crate::{Deputy, Hook, deputy};
use std::sync::Arc;

fn able() -> Deputy {
    Deputy {
        chosen: None,
        able: vec![("@fuyu/phone".into(), words("手机", "Phone"))],
    }
}

#[test]
fn the_row_shows_only_when_someone_could_answer() {
    assert!(deputy::section(&Deputy::default(), &[], Lang::Zh).is_none());
    let section = deputy::section(&able(), &[], Lang::En).unwrap();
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
    let section = deputy::section(&chosen, &[], Lang::Zh).unwrap();
    assert_eq!(section.fields.len(), 2);
    assert!(matches!(section.fields[1].control, Control::Button { .. }));
}

#[gpui::test]
fn choosing_and_turning_off_reach_the_store(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    *lock(&fake.deputy) = able();
    let (page, cx) = show_page(cx, Arc::clone(&fake));
    let form = page.read_with(cx, |page, _| page.form.clone());
    form.update(cx, |_, cx| {
        cx.emit(FormEvent::Change {
            key: deputy::KEY.into(),
            value: Value::Text("@fuyu/phone".into()),
        });
    });
    cx.run_until_parked();
    assert_eq!(lock(&fake.deputy).chosen.as_deref(), Some("@fuyu/phone"));
    form.update(cx, |_, cx| cx.emit(FormEvent::Press(deputy::OFF.into())));
    cx.run_until_parked();
    assert_eq!(lock(&fake.deputy).chosen, None);
}

#[gpui::test]
fn a_refused_choice_is_said_and_read_back(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    *lock(&fake.deputy) = able();
    *lock(&fake.refuses) = true;
    let (page, cx) = show_page(cx, Arc::clone(&fake));
    let form = page.read_with(cx, |page, _| page.form.clone());
    form.update(cx, |_, cx| {
        cx.emit(FormEvent::Change {
            key: deputy::KEY.into(),
            value: Value::Text("@fuyu/phone".into()),
        });
    });
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert!(page.problem.is_some());
        assert_eq!(page.deputy.chosen, None);
    });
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
    assert!(deputy::section(&none, &[shared(1)], Lang::En).is_none());
    let section = deputy::section(&none, &[shared(2)], Lang::En).unwrap();
    assert_eq!(section.fields.len(), 1);
    assert_eq!(section.fields[0].key.as_ref(), "hooks:claude");
}

#[gpui::test]
fn choosing_who_takes_an_agent_reaches_the_store(cx: &mut TestAppContext) {
    let fake = Arc::new(Fake::default());
    *lock(&fake.hooks) = vec![shared(2)];
    let (page, cx) = show_page(cx, Arc::clone(&fake));
    let form = page.read_with(cx, |page, _| page.form.clone());
    form.update(cx, |_, cx| {
        cx.emit(FormEvent::Change {
            key: "hooks:claude".into(),
            value: Value::Text("@a/two".into()),
        });
    });
    cx.run_until_parked();
    assert_eq!(lock(&fake.hooks)[0].taker.as_deref(), Some("@a/two"));
}
