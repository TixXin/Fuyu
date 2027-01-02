use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Contract, decode, encode};

use super::*;

fn done<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("future was not ready"),
    }
}

#[test]
fn public_only_defaults_to_false_and_round_trips_in_camel_case() {
    let plain: Request = decode(br#"{"url":"https://example.org/"}"#).unwrap();
    assert!(!plain.public_only);

    let strict = Request::new("https://example.org/".into()).with_public_only(true);
    assert!(strict.public_only);
    let encoded = encode(&strict).unwrap();
    let text = std::str::from_utf8(&encoded).unwrap();
    assert!(text.contains(r#""publicOnly":true"#), "{text}");
    let decoded: Request = decode(&encoded).unwrap();
    assert_eq!(decoded, strict);

    let fake = Arc::new(FakeNet::default());
    fake.answer(vec![
        Chunk::head(200, "https://example.org/".into(), vec![], false, Validators::new()),
        Chunk::end(0),
    ]);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&seen);
    let wire = NetV1::serve(fake.clone());
    let parts = fuyu_api::Parts::new(Arc::new(move |bytes| {
        keep.lock().unwrap().push(bytes);
    }));
    done(wire.call(Caller::default(), "request", encoded, parts)).unwrap();
    assert_eq!(fake.asked(), [strict]);
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn a_provider_may_reject_unsupported_requests_through_the_contract() {
    struct Unsupported;
    impl Net for Unsupported {
        fn proxy_for(&self, _: Caller, _: String) -> BoxFuture<'_, Result<Option<String>, Failure>> {
            Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unsupported")) })
        }

        fn request(&self, _: Caller, _: Request, _: Out<Chunk>) -> BoxFuture<'_, Result<(), Failure>> {
            Box::pin(async { Err(Failure::new(Failure::UNSUPPORTED, "unsupported")) })
        }
    }

    let client = NetV1::proxy(NetV1::serve(Arc::new(Unsupported)));
    let out = Out::new(fuyu_api::Parts::default());
    let failure = done(client.request(
        Caller::default(),
        Request::new("https://example.org/".into()).with_public_only(true),
        out,
    ))
    .unwrap_err();
    assert!(failure.is(Failure::UNSUPPORTED));
}
