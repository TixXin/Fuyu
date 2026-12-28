use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure, Json, decode, encode};
use fuyu_system_base::Bytes;

use crate::net::ProxyChoice;

use super::{Dial, FakeLinks, Happened, Links, MAX_MESSAGE, Send};

fn now<T>(future: impl std::future::Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("expected immediate reply"),
    }
}

#[test]
fn wire_formats_stay_compatible_for_old_and_binary_frames() {
    let old_send: Send = decode(br#"{"link":7,"text":"hello"}"#).unwrap();
    assert_eq!(old_send.link, 7);
    assert_eq!(old_send.text, "hello");
    assert_eq!(old_send.binary, None);
    let encoded: Json = decode(&encode(&old_send).unwrap()).unwrap();
    assert_eq!(encoded.get("binary"), None);
    assert_eq!(encoded["text"].as_str(), Some("hello"));

    let bin_send: Send = decode(br#"{"link":7,"binary":"AQID"}"#).unwrap();
    assert_eq!(bin_send.link, 7);
    assert!(bin_send.text.is_empty());
    assert_eq!(bin_send.binary, Some(Bytes::new(vec![1, 2, 3])));

    let old_dial: Dial = decode(br#"{"name":"ha","url":"ws://127.0.0.1:8123/api/websocket"}"#).unwrap();
    assert!(old_dial.headers.is_empty());
    assert!(old_dial.protocols.is_empty());
    assert_eq!(old_dial.proxy, ProxyChoice::User);

    let full_dial = Dial::new()
        .with_name("ha".into())
        .with_url("wss://ha.example/api/websocket".into())
        .with_headers(vec![("Authorization".into(), "Bearer tok".into())])
        .with_protocols(vec!["ha.v1".into()])
        .with_proxy(ProxyChoice::Direct);
    let round: Dial = decode(&encode(&full_dial).unwrap()).unwrap();
    assert_eq!(round, full_dial);
    let shown = format!("{full_dial:?}");
    assert!(shown.contains("Authorization"));
    assert!(!shown.contains("Bearer tok"));

    let binary_event = Happened::binary(9, Bytes::new(vec![0, 255]));
    let raw = encode(&binary_event).unwrap();
    let value: Json = decode(&raw).unwrap();
    assert_eq!(value["kind"].as_str(), Some("binary"));
    assert_eq!(value["data"].as_str(), Some("AP8="));
    let decoded: Happened = decode(&raw).unwrap();
    assert_eq!(decoded, binary_event);
}

#[test]
fn fake_links_tracks_text_and_binary_separately_and_checks_bounds() {
    let fake = FakeLinks::default();
    fake.seen().open.push(1);

    now(fake.send(Caller::default(), Send::new(1, "hi".into()))).unwrap();
    now(fake.send(Caller::default(), Send::binary(1, Bytes::new(vec![4, 5])))).unwrap();
    assert_eq!(fake.seen().sent, vec![(1, "hi".to_owned())]);
    assert_eq!(fake.seen().sent_binary, vec![(1, Bytes::new(vec![4, 5]))]);

    let both = Send::new(1, "hi".into()).with_binary(Some(Bytes::new(vec![1])));
    let err = now(fake.send(Caller::default(), both)).unwrap_err();
    assert_eq!(err.code, Failure::BAD_PARAMS);

    let huge = Send::binary(1, Bytes::new(vec![0; MAX_MESSAGE as usize + 1]));
    let err = now(fake.send(Caller::default(), huge)).unwrap_err();
    assert_eq!(err.code, Failure::BAD_PARAMS);
}
