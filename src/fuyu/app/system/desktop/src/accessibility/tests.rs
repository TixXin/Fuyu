use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use app_system_base::{
    Error,
    contract::Caller,
    flow::{Heard, begin},
    oneshot,
};
use fuyu_system_desktop::accessibility::{Accessibility, Kind};
use serde_json::{Value, json};

use super::*;

#[derive(Clone)]
struct Fake(Arc<Mutex<Result<Focused>>>);

impl Fake {
    fn new(now: Result<Focused>) -> Self {
        Self(Arc::new(Mutex::new(now)))
    }

    fn set(&self, now: Result<Focused>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = now;
    }
}

impl Focus for Fake {
    fn open_reader(&self) -> Reader {
        let now = Arc::clone(&self.0);
        Box::new(move || now.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
}

const PASSWORD: Focused = Focused {
    kind: Kind::Edit,
    password: true,
    own: false,
};

#[test]
fn the_focused_control_is_answered_and_a_failure_keeps_its_code() {
    let service = AccessibilityService(Arc::new(Fake::new(Ok(PASSWORD))));
    let answer = oneshot::wait(service.focused(Caller::default(), ()));
    assert_eq!(answer.ok(), Some(PASSWORD));
    let service = AccessibilityService(Arc::new(Fake::new(Err(Error::not_found("nothing")))));
    let answer = oneshot::wait(service.focused(Caller::default(), ()));
    assert_eq!(
        answer.err().map(|failure| failure.code),
        Some("not-found".into())
    );
}

fn wait_for(heard: &Heard) -> Vec<Value> {
    for _ in 0..500 {
        let seen = heard.take();
        if !seen.is_empty() {
            return seen;
        }
        thread::sleep(Duration::from_millis(10));
    }
    Vec::new()
}

#[test]
fn a_change_of_focus_is_passed_on_until_the_flow_is_dropped() {
    let fake = Fake::new(Ok(PASSWORD));
    let heard = Heard::default();
    let mut flow = watch_focused(Arc::new(fake.clone()), heard.out());
    assert!(begin(&mut flow).is_pending());
    let password = json!({"kind": "edit", "password": true, "own": false});
    assert_eq!(wait_for(&heard), [password]);
    fake.set(Err(Error::not_found("nothing")));
    assert_eq!(wait_for(&heard), [Value::Null]);
    drop(flow);
    for _ in 0..500 {
        if Arc::strong_count(&fake.0) == 1 {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the thread did not stop");
}

#[test]
fn taking_the_permission_away_ends_what_was_known_about_the_focus() {
    let fake = Fake::new(Ok(PASSWORD));
    let heard = Heard::default();
    let mut flow = watch_focused(Arc::new(fake.clone()), heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(wait_for(&heard).len(), 1);
    fake.set(Err(Error::os_permission("accessibility", "taken away")));
    assert_eq!(wait_for(&heard), [Value::Null]);
    fake.set(Ok(PASSWORD));
    assert_eq!(wait_for(&heard)[0]["password"], json!(true));
}
