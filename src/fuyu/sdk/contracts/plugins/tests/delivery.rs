use std::task::{Context, Poll, Waker};

use fuyu_api::{BoxFuture, Caller, DeliveryState, Failure};
use fuyu_contracts_plugins::{
    intents::{Dispatch, FakeIntents, Find, Intents, Kind, MAX_FILES, Payload, Receipt, Target},
    notifications::{Action, FakeNotifications, Notifications, Show},
    services::{FakeServices, Phase, Services},
};

fn now<T>(mut call: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    let Poll::Ready(answer) = call.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("the fake should answer immediately");
    };
    answer
}

const FILES: Find = Find { kind: Kind::Files, count: 2 };

fn handler(plugin: &str, command: &str) -> (Kind, Target) {
    (Kind::Files, Target {
        plugin: plugin.into(), command: command.into(), title: "打开".into(), ticket: 0,
    })
}

fn choices(fake: &FakeIntents, sender: &str) -> Vec<Target> {
    now(fake.find(Caller::of(&sender.into()), FILES)).unwrap()
}

fn files(target: &Target) -> Dispatch {
    Dispatch { target: target.clone(), payload: Payload::Files(vec!["b".into(), "a".into()]) }
}

fn send(fake: &FakeIntents, sender: &str, target: &Target) -> Result<Receipt, Failure> {
    now(fake.dispatch(Caller::of(&sender.into()), files(target)))
}

#[test]
fn an_offer_belongs_to_one_sender_and_one_kind_and_can_only_be_used_once() {
    let fake = FakeIntents::default();
    let sender = Caller::of(&"sender".into());
    let available = || now(fake.find(sender.clone(), FILES)).unwrap();
    assert!(available().is_empty());
    fake.set(vec![handler("first", "open"), handler("second", "open")]);
    let choices = available();
    let picked = files(&choices[1]);
    assert!(now(fake.dispatch(Caller::default(), picked.clone())).unwrap_err().is(Failure::PEER_GONE));
    let wrong = Dispatch { payload: Payload::Text("x".into()), ..picked.clone() };
    assert!(now(fake.dispatch(sender.clone(), wrong)).unwrap_err().is(Failure::BAD_PARAMS));
    assert_eq!(now(fake.dispatch(sender.clone(), picked.clone())).unwrap().plugin, "second");
    assert!(send(&fake, "sender", &choices[1]).unwrap_err().is(Failure::PEER_GONE));
    assert!(send(&fake, "sender", &choices[0]).unwrap_err().is(Failure::PEER_GONE));
    assert!(now(fake.find(sender, Find { count: MAX_FILES + 1, ..FILES })).is_err());
    assert_eq!(fake.sent(), [picked]);
}

#[test]
fn removing_and_restoring_an_identical_handler_never_redirects_the_old_choice() {
    let fake = FakeIntents::default();
    let a = handler("a", "open");
    let b = handler("b", "open");
    fake.set(vec![a.clone(), b.clone()]);
    let old = choices(&fake, "sidebar");
    let other = choices(&fake, "sidebar");
    fake.set(vec![b.clone()]);
    fake.set(vec![a, b]);
    let fresh = choices(&fake, "sidebar");

    let mut forged = files(&other[0]);
    forged.target.title = "Open".into();
    let short = Dispatch { payload: Payload::Files(vec!["b".into()]), ..files(&other[0]) };
    for bad in [forged, short] {
        let error = now(fake.dispatch(Caller::of(&"sidebar".into()), bad)).unwrap_err();
        assert!(error.is(Failure::BAD_PARAMS));
    }
    for target in [&old[0], &old[0], &old[1]] {
        assert!(send(&fake, "sidebar", target).unwrap_err().is(Failure::PEER_GONE));
    }
    assert!(fake.sent().is_empty());
    assert_eq!(send(&fake, "sidebar", &other[1]).unwrap().plugin, "b");
    assert_eq!(send(&fake, "sidebar", &fresh[0]).unwrap().plugin, "a");
    assert_eq!(fake.sent(), [files(&other[1]), files(&fresh[0])]);
}

#[test]
fn changing_one_kind_keeps_the_other_command_but_reinstall_and_rollback_retire_both() {
    let fake = FakeIntents::default();
    let open = handler("a", "open");
    let mut preview = handler("a", "preview");
    fake.set(vec![open.clone(), preview.clone()]);
    let old = choices(&fake, "sidebar");
    let kept = choices(&fake, "sidebar");
    fake.set(vec![(Kind::Text, open.1.clone()), preview.clone()]);
    preview.1.title = "Preview".into();
    fake.set(vec![preview.clone(), open.clone()]);
    assert!(send(&fake, "sidebar", &old[0]).unwrap_err().is(Failure::PEER_GONE));
    let mut edited = kept[1].clone();
    edited.title = preview.1.title.clone();
    assert!(send(&fake, "sidebar", &edited).unwrap_err().is(Failure::BAD_PARAMS));
    assert_eq!(send(&fake, "sidebar", &kept[1]).unwrap().command, "preview");

    let before = choices(&fake, "sidebar");
    let another = choices(&fake, "sidebar");
    fake.reinstall("a");
    assert!(send(&fake, "sidebar", &before[0]).unwrap_err().is(Failure::PEER_GONE));
    let replacement = choices(&fake, "sidebar");
    fake.reinstall("a");
    for target in [&another[1], &replacement[0]] {
        assert!(send(&fake, "sidebar", target).unwrap_err().is(Failure::PEER_GONE));
    }
    let restored = choices(&fake, "sidebar");
    fake.set(vec![preview, open]);
    assert_eq!(send(&fake, "sidebar", &restored[0]).unwrap().command, "preview");
    assert_eq!(fake.sent(), [files(&kept[1]), files(&restored[0])]);
}

#[test]
fn losing_a_declaration_only_affects_receivers_but_disabling_affects_both_roles() {
    let fake = FakeIntents::default();
    let both = vec![handler("a", "open"), handler("b", "open")];
    fake.set(both.clone());
    let first = choices(&fake, "a");
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].plugin, "b");
    let via = Caller::new().with_path(vec!["a".into(), "sidebar".into()]);
    let through_a = now(fake.find(via, FILES)).unwrap();
    assert_eq!(through_a.len(), 1);
    assert_eq!(through_a[0].plugin, "b");
    fake.set(vec![both[1].clone()]);
    fake.set(both);
    send(&fake, "a", &first[0]).unwrap();

    let from_a = choices(&fake, "a");
    let to_a = choices(&fake, "sidebar");
    let to_b = choices(&fake, "sidebar");
    fake.set_enabled("a", false);
    let during = choices(&fake, "sidebar");
    assert_eq!(during.len(), 1);
    assert_eq!(during[0].plugin, "b");
    assert!(now(fake.find(Caller::of(&"a".into()), FILES)).unwrap_err().is(Failure::PEER_GONE));
    fake.set_enabled("a", true);
    assert!(send(&fake, "a", &from_a[0]).unwrap_err().is(Failure::PEER_GONE));
    assert!(send(&fake, "sidebar", &to_a[0]).unwrap_err().is(Failure::PEER_GONE));
    send(&fake, "sidebar", &to_b[1]).unwrap();

    let sender = choices(&fake, "sidebar");
    let independent = choices(&fake, "b");
    fake.reinstall("sidebar");
    assert!(send(&fake, "sidebar", &sender[0]).unwrap_err().is(Failure::PEER_GONE));
    send(&fake, "b", &independent[0]).unwrap();
    assert_eq!(fake.sent(), [files(&first[0]), files(&to_b[1]), files(&independent[0])]);
}

#[test]
fn each_sender_gets_32_nonempty_groups_even_when_queries_are_interleaved() {
    let fake = FakeIntents::default();
    fake.set(vec![handler("a", "open")]);
    let owners = ["left", "right"];
    let pair = || owners.map(|owner| choices(&fake, owner).remove(0));
    let oldest = pair();
    let next = pair();
    for _ in 2..32 {
        pair();
    }
    for (i, owner) in owners.into_iter().enumerate() {
        let empty = Find { kind: Kind::Text, count: 1 };
        assert!(now(fake.find(Caller::of(&owner.into()), empty)).unwrap().is_empty());
        let mut wrong = oldest[i].clone();
        wrong.command = "other".into();
        assert!(send(&fake, owner, &wrong).unwrap_err().is(Failure::BAD_PARAMS));
        let newest = choices(&fake, owner);
        assert!(send(&fake, owner, &oldest[i]).unwrap_err().is(Failure::PEER_GONE));
        send(&fake, owner, &next[i]).unwrap();
        send(&fake, owner, &newest[0]).unwrap();
    }
    assert_eq!(fake.sent().len(), 4);
}

#[test]
fn withdrawn_groups_free_their_slots_without_evicting_an_older_file_choice() {
    let fake = FakeIntents::default();
    let open = handler("a", "open");
    fake.set(vec![open.clone(), (Kind::Text, open.1.clone())]);
    let oldest = choices(&fake, "sidebar");
    let sender = Caller::of(&"sidebar".into());
    for _ in 1..32 {
        let text = now(fake.find(sender.clone(), Find { kind: Kind::Text, count: 1 })).unwrap();
        assert_eq!(text.len(), 1);
    }
    fake.set(vec![open]);
    let newest = choices(&fake, "sidebar");
    send(&fake, "sidebar", &oldest[0]).unwrap();
    send(&fake, "sidebar", &newest[0]).unwrap();
    assert_eq!(fake.sent(), [files(&oldest[0]), files(&newest[0])]);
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

#[test]
fn a_locked_screen_still_takes_notifications_but_no_button_presses() {
    let fake = FakeNotifications::default();
    fake.set_locked(true);
    let sent = now(fake.show(Caller::default(), Show {
        id: "n".into(), title: "Done".into(), actions: vec![Action { action: "go".into(), label: "Open".into() }], ..Show::default()
    })).unwrap();
    assert_eq!(sent.state, DeliveryState::Shown);
    assert!(fake.press("n", sent.revision, Some("go")).is_none());
    assert_eq!(fake.press("n", sent.revision, None).unwrap().seq, sent.revision);
}

#[test]
fn call_returns_the_text_and_keeps_both_kinds_of_choice_apart() {
    let fake = FakeIntents::default();
    let sender = Caller::of(&"sender".into());
    let (_, target) = handler("editor", "tidy");
    fake.set_answering(vec![(Kind::Text, target, Ok("done".into()))]);
    let payload = Payload::Text("raw".into());
    assert!(now(fake.find(sender.clone(), payload.query().unwrap())).unwrap().is_empty());
    let target = now(fake.answering(sender.clone(), payload.clone())).unwrap().remove(0);
    let request = Dispatch { target, payload: payload.clone() };
    assert_eq!(now(fake.call(sender.clone(), request.clone())).unwrap().text, "done");
    assert!(now(fake.call(sender.clone(), request)).unwrap_err().is(Failure::PEER_GONE));
    let target = now(fake.answering(sender.clone(), payload.clone())).unwrap().remove(0);
    let refused = now(fake.dispatch(sender, Dispatch { target, payload })).unwrap_err();
    assert!(refused.is(Failure::BAD_PARAMS));
}

#[test]
fn a_choice_made_before_a_reinstall_cannot_be_called() {
    let fake = FakeIntents::default();
    let sender = Caller::of(&"sender".into());
    let (_, target) = handler("editor", "tidy");
    fake.set_answering(vec![(Kind::Text, target, Err(Failure::new(Failure::TIMEOUT, "slow")))]);
    let payload = Payload::Text("raw".into());
    let target = now(fake.answering(sender.clone(), payload.clone())).unwrap().remove(0);
    fake.reinstall("editor");
    let gone = now(fake.call(sender.clone(), Dispatch { target, payload: payload.clone() })).unwrap_err();
    assert!(gone.is(Failure::PEER_GONE));
    let target = now(fake.answering(sender.clone(), payload.clone())).unwrap().remove(0);
    assert!(now(fake.call(sender, Dispatch { target, payload })).unwrap_err().is(Failure::TIMEOUT));
}
