use std::task::{Context, Poll, Waker};

use fuyu_api::{BoxFuture, Caller, Failure, decode, encode};
use fuyu_contracts_plugins::own_settings::{FakeOwnSettings, OwnSettings, Patch};

fn now<T>(mut call: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    let Poll::Ready(answer) = call.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("the fake should answer immediately");
    };
    answer
}

#[test]
fn a_patch_carries_what_was_seen_and_a_newer_value_wins() {
    let shown = [("city".to_owned(), "a".into()), ("unit".to_owned(), "c".into())].into();
    let patch = Patch::new().put(&shown, "city", "b").reset(&shown, "unit").put(&shown, "new", 1);
    assert_eq!(patch.seen, shown);
    assert_eq!(decode::<Patch>(&encode(&patch).unwrap()).unwrap(), patch);
    let host = FakeOwnSettings::default();
    host.set_current([("city".to_owned(), "z".into())].into());
    let refused = now(host.patch(Caller::default(), patch.clone())).unwrap_err();
    assert!(refused.is(Failure::CONFLICT));
    assert!(host.patches().is_empty());
    host.set_current(shown);
    now(host.patch(Caller::default(), patch)).unwrap();
    assert_eq!(host.current(), [("city".to_owned(), "b".into()), ("new".to_owned(), 1.into())].into());
}
