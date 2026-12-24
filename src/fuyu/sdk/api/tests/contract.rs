use std::{
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use fuyu_api::{
    BoxFuture, Caller, Contract, Failure, Inbound, Out, Parts, SignalKind, Unknown, read_batch, service,
};

service! {
    pub trait Echo as EchoV1 = "echo/v1" {
        state status -> String;
        async fn shout(String) -> String;
        event heard(u32) -> String;
        stream fn count(u32) -> u32;
    }
}

struct Loud;

impl Echo for Loud {
    fn shout(&self, caller: Caller, request: String) -> BoxFuture<'_, Result<String, Failure>> {
        Box::pin(async move { Ok(format!("{}{}!", caller.plugin().unwrap_or(""), request.to_uppercase())) })
    }

    fn count(&self, _caller: Caller, request: u32, out: Out<u32>) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { (1..=request).try_for_each(|n| out.send(&n)) })
    }
}

fn now<T>(future: BoxFuture<'_, T>) -> T {
    let mut future = future;
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("still pending"),
    }
}

#[test]
fn a_call_goes_through_the_untyped_side_and_back() {
    let typed = EchoV1::proxy(EchoV1::serve(Arc::new(Loud)));
    let caller = Caller::of(&Arc::from("a:"));
    assert_eq!(now(typed.shout(caller, "hi".into())), Ok("a:HI!".into()));

    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&seen);
    let parts = Parts::new(Arc::new(move |body| keep.lock().unwrap().push(body)));
    now(typed.count(Caller::default(), 3, Out::new(parts))).unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3);

    let wire = EchoV1::serve(Arc::new(Loud));
    let missing = now(wire.call(Caller::default(), "whisper", b"null".to_vec(), Parts::default())).unwrap_err();
    assert!(missing.is(Failure::NO_METHOD));
    let wrong = now(wire.call(Caller::default(), "shout", b"5".to_vec(), Parts::default())).unwrap_err();
    assert!(wrong.is(Failure::BAD_PARAMS));
}

#[test]
fn states_and_events_are_listed_in_any_declaration_order() {
    assert_eq!(EchoV1::METHODS, ["shout", "count"]);
    assert_eq!(EchoV1::STATES, ["status"]);
    assert_eq!(EchoV1::EVENTS, ["heard"]);
    assert_eq!((EchoV1::status().name, EchoV1::status().kind), ("status", SignalKind::State));
    assert_eq!((EchoV1::heard().service, EchoV1::heard().kind), ("echo/v1", SignalKind::Event));
}

#[test]
fn one_unknown_message_does_not_drop_the_batch() {
    let batch = br#"[{"cancel":{"id":1}},{"from-the-future":{"id":7,"x":true}},{"note-only":{}},{"cancel":{"id":2}}]"#;
    let read = read_batch::<Inbound>(batch);
    assert!(matches!(read[0], Ok(Inbound::Cancel { id: 1 })));
    assert!(matches!(read[1], Err(Unknown { id: Some(7) })));
    assert!(matches!(read[2], Err(Unknown { id: None })));
    assert!(matches!(read[3], Ok(Inbound::Cancel { id: 2 })));
}
