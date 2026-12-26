use std::task::{Context, Poll, Waker};

use fuyu_api::{BoxFuture, Caller, DeliveryState, Failure};
use fuyu_contracts_plugins::{
    intents::{Dispatch, FakeIntents, Find, Intents, Kind, MAX_FILES, Payload, Target},
    notifications::{FakeNotifications, Notifications, Show},
    services::{FakeServices, Phase, Services},
};

fn now<T>(mut call: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    let Poll::Ready(answer) = call.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("the fake should answer immediately");
    };
    answer
}

#[test]
fn an_offer_belongs_to_one_sender_and_one_kind_and_can_only_be_used_once() {
    let fake = FakeIntents::default();
    let sender = Caller::of(&"sender".into());
    let query = Find { kind: Kind::Files, count: 2 };
    let available = || now(fake.find(sender.clone(), query)).unwrap();
    assert!(available().is_empty());
    let target = |name: &str| (Kind::Files, Target {
        plugin: name.into(), command: "open".into(), title: name.into(), ticket: 0,
    });
    fake.set(vec![target("first"), target("second")]);
    let choices = available();
    let files = Payload::Files(vec!["b".into(), "a".into()]);
    let picked = Dispatch { target: choices[1].clone(), payload: files.clone() };
    assert!(now(fake.dispatch(Caller::default(), picked.clone())).is_err());
    let wrong = Dispatch { payload: Payload::Text("x".into()), ..picked.clone() };
    assert!(now(fake.dispatch(sender.clone(), wrong)).unwrap_err().is(Failure::BAD_PARAMS));
    assert_eq!(now(fake.dispatch(sender.clone(), picked.clone())).unwrap().plugin, "second");
    let other = Dispatch { target: choices[0].clone(), payload: files };
    assert!(now(fake.dispatch(sender.clone(), other)).unwrap_err().is(Failure::PEER_GONE));
    assert!(now(fake.find(sender, Find { count: MAX_FILES + 1, ..query })).is_err());
    assert_eq!(fake.sent(), [picked]);
}

#[test]
fn snapshots_only_report_exact_names_and_keep_input_order() {
    let fake = FakeServices::default();
    let changed = fake.set("reader/v2", Some("a"), Phase::Starting);
    let query = || now(fake.resolve(Caller::default(), vec!["reader/v1".into(), "reader/v2".into()])).unwrap();
    let snapshot = query();
    assert_eq!(snapshot[0].phase, Phase::Missing);
    assert_eq!(snapshot[1].phase, Phase::Starting);
    assert_eq!(snapshot[0].revision, changed.revision);
    fake.set("reader/v2", Some("b"), Phase::Ready);
    let next = query();
    assert!(next[1].revision > changed.revision);
    assert_eq!(next[1].provider.as_deref(), Some("b"));
}

#[test]
fn closing_replacing_and_refusing_a_notification_retire_old_callbacks() {
    let fake = FakeNotifications::default();
    let show = || now(fake.show(Caller::default(), Show {
        id: "n".into(), title: "Done".into(), replace: true, ..Show::default()
    })).unwrap();
    let old = show();
    let current = show();
    assert!(fake.press("n", old.revision, None).is_none());
    assert!(fake.press("n", current.revision, Some("wrong")).is_none());
    assert_eq!(fake.press("n", current.revision, None).unwrap().seq, current.revision);
    assert!(fake.press("n", current.revision, None).is_none());
    let closed = show();
    now(fake.close(Caller::default(), "n".into())).unwrap();
    assert!(fake.press("n", closed.revision, None).is_none());
    fake.respond(DeliveryState::Unavailable);
    assert_eq!(show().state, DeliveryState::Unavailable);
}
