use std::{
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{BoxFuture, Caller, Contract, decode};

use super::*;

fn now<T>(mut call: BoxFuture<'_, Result<T, Failure>>) -> Result<T, String> {
    match call.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => answer.map_err(|error| error.code),
        Poll::Pending => panic!("the fake must answer immediately"),
    }
}

fn caller(name: &str) -> Caller {
    Caller::of(&Arc::from(name))
}

#[test]
fn required_fields_and_binary_data_survive_the_wire() {
    let body = br#"{"id":9007199254740993,"data":"AgD/Aw==","future":true}"#;
    let frame = Bytes(vec![2, 0, 255, 3]);
    assert_eq!(decode::<Write>(body).unwrap(), Write::new(9_007_199_254_740_993, frame));
    for invalid in [
        r#"{"id":1}"#,
        r#"{"data":"AA=="}"#,
        r#"{"id":1,"data":null}"#,
        r#"{"id":1,"data":[0]}"#,
        r#"{"id":1,"data":"%"}"#,
    ] {
        assert!(decode::<Write>(invalid.as_bytes()).unwrap_err().is(Failure::BAD_PARAMS));
    }
    assert!(decode::<Open>(br#"{"host":"device","port":1}"#).is_err());
    assert!(decode::<Read>(br#"{"id":1,"most":2,"timeoutMs":null}"#).is_err());
    assert!(decode::<Got>(br#"{"data":""}"#).is_err());
    assert!(decode::<Close>(b"{}").is_err());
}

#[test]
fn invalid_bounds_never_turn_into_an_empty_read_or_a_default_timeout() {
    assert!(Open::new("device", 0, 1).checked_host().is_err());
    for ms in [0, MAX_WAIT_MS + 1] {
        assert!(Open::new("device", 1, ms).checked_host().is_err());
        assert!(Read::new(1, 1, ms).validate().is_err());
    }
    for most in [0, MAX_READ + 1] {
        assert!(Read::new(1, most, 1).validate().is_err());
    }
    assert!(Read::new(1, MAX_READ, MAX_WAIT_MS).validate().is_ok());
    assert!(Write::new(1, Bytes::default()).validate().is_err());
    assert!(Write::new(1, Bytes(vec![0; MAX_WRITE + 1])).validate().is_err());
    assert!(Write::new(1, Bytes(vec![0; MAX_WRITE])).validate().is_ok());
}

#[test]
fn a_timeout_preserves_the_stream_and_eof_differs_from_a_reset() {
    let fake = Arc::new(FakeTcp::default());
    fake.serve("::1", 1234, Bytes::default(), false);
    let tcp = TcpV1::proxy(TcpV1::serve(fake.clone()));
    let me = || caller("a");
    let open = || now(tcp.open(me(), Open::new("[::1]", 1234, 100))).unwrap().id;
    let id = open();
    let read = || now(tcp.read(me(), Read::new(id, 2, 100)));
    let frame = Write::new(id, Bytes(vec![0, 255, 0]));
    assert_eq!(now(tcp.write(caller("b"), frame.clone())).unwrap_err(), "gone");
    now(tcp.close(caller("b"), Close::new(id))).unwrap();
    now(tcp.write(me(), frame.clone())).unwrap();
    assert_eq!(fake.take_writes(), [frame]);
    assert_eq!(read().unwrap_err(), "timeout");
    fake.send(id, Bytes(vec![1, 0, 255]), true).unwrap();
    assert_eq!(read().unwrap(), Got::new(Bytes(vec![1, 0])));
    assert_eq!(read().unwrap(), Got::new(Bytes(vec![255])));
    let end = read().unwrap();
    assert!(end.end && end.data.0.is_empty());
    assert_eq!(read().unwrap_err(), "gone");
    let next = open();
    fake.cut(next);
    assert_eq!(now(tcp.read(me(), Read::new(next, 1, 100))).unwrap_err(), "gone");
    assert_eq!(fake.open_count(), 0);
}

#[test]
fn releasing_one_plugin_leaves_the_other_plugins_quota_and_connection_intact() {
    let fake = FakeTcp::default();
    fake.serve("device.test", 1234, Bytes(vec![0]), false);
    let open = |name| now(fake.open(caller(name), Open::new("device.test", 1234, 1)));
    for _ in 0..MAX_OPEN {
        open("a").unwrap();
    }
    assert_eq!(open("a").unwrap_err(), "busy");
    let id = open("b").unwrap().id;
    fake.release("a");
    assert_eq!(fake.open_count(), 1);
    assert_eq!(now(fake.read(caller("a"), Read::new(id, 1, 1))).unwrap_err(), "gone");
    assert_eq!(now(fake.read(caller("b"), Read::new(id, 1, 1))).unwrap().data.0, [0]);
}
