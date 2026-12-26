use std::future::Future;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_capture::actions::{
    Action, Actions, FakeScreenshotActions, Picture, Place, Ran, Run, ScreenshotActions,
};
use fuyu_contracts_capture::screenshots::{Take, Then};
use fuyu_plugin::api::{Caller, Failure};
use serde_json::{from_value, json, to_value};

fn now<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    let mut work = Box::pin(work);
    match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("a fake answers at once"),
    }
}

#[test]
fn a_button_that_says_little_is_on_the_card_and_in_the_history() {
    let action: Action = from_value(json!({ "id": "shelf", "title": "Shelf" })).expect("action");
    assert_eq!(
        action,
        Action {
            id: "shelf".into(),
            title: "Shelf".into(),
            ..Action::default()
        }
    );
    assert_eq!(action.places, [Place::Card, Place::History]);
    assert_eq!(
        (action.order, action.key.as_str(), action.reads_text),
        (100, "", false)
    );
}

#[test]
fn a_run_names_its_plugin_and_button() {
    let run = Run {
        run: 7,
        plugin: "@fuyu/todos".into(),
        action: "todo".into(),
        place: Place::Toolbar,
        picture: Picture::default(),
    };
    assert!(run.is_for("@fuyu/todos", "todo"));
    assert!(!run.is_for("@fuyu/todos", "note") && !run.is_for("@fuyu/notes", "todo"));
    let sent = to_value(&run).expect("run");
    assert_eq!(sent["place"], "toolbar");
    assert!(sent["picture"].get("at").is_none());
}

#[test]
fn a_picture_is_copied_unless_it_is_to_be_saved() {
    assert_eq!(
        from_value::<Take>(json!({ "path": "C:/a.png" }))
            .expect("take")
            .then,
        Then::Copy
    );
    assert_eq!(
        from_value::<Take>(json!({ "path": "C:/a.png", "then": "save" }))
            .expect("take")
            .then,
        Then::Save
    );
}

#[test]
fn the_fake_keeps_the_last_buttons_and_every_report_and_can_be_off() {
    let fake = FakeScreenshotActions::default();
    let named = |id: &str| Actions {
        actions: vec![Action {
            id: id.into(),
            ..Action::default()
        }],
    };
    now(fake.set(Caller::default(), named("a"))).expect("set");
    now(fake.set(Caller::default(), named("b"))).expect("set");
    assert_eq!(
        fake.actions()
            .iter()
            .map(|action| action.id.as_str())
            .collect::<Vec<_>>(),
        ["b"]
    );
    assert!(
        now(fake.ran(
            Caller::default(),
            Ran {
                run: 3,
                ..Ran::default()
            }
        ))
        .expect("ran")
    );
    assert_eq!(fake.reports()[0].run, 3);
    fake.set_off(true);
    assert_eq!(
        now(fake.set(Caller::default(), named("c")))
            .expect_err("off")
            .code,
        "not-ready"
    );
}
