use std::{
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{BoxFuture, Caller, Contract, decode};
use fuyu_system_base::blob::{Blob, FakeBlob, Read as BlobRead};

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
fn wire_fields_default_same_user_to_true_and_reject_bad_shapes() {
    let open = decode::<Open>(br#"{"address":"/tmp/app.sock","timeoutMs":5000,"future":1}"#).unwrap();
    assert_eq!(open, Open::new("/tmp/app.sock", 5_000));
    assert!(open.same_user);
    let relaxed = decode::<Open>(br#"{"address":"/tmp/app.sock","timeoutMs":5000,"sameUser":false}"#).unwrap();
    assert!(!relaxed.same_user);
    for invalid in [
        r#"{"address":"/tmp/app.sock"}"#,
        r#"{"timeoutMs":5000}"#,
        r#"{"address":"/tmp/app.sock","timeoutMs":5000,"sameUser":null}"#,
        r#"{"address":"/tmp/app.sock","timeoutMs":5000,"sameUser":"yes"}"#,
    ] {
        assert!(decode::<Open>(invalid.as_bytes()).unwrap_err().is(Failure::BAD_PARAMS));
    }
    let body = br#"{"id":9007199254740993,"data":"AgD/Aw==","future":true}"#;
    assert_eq!(decode::<Write>(body).unwrap(), Write::new(9_007_199_254_740_993, Bytes(vec![2, 0, 255, 3])));
    let wb = decode::<WriteBlob>(br#"{"id":1,"blob":9}"#).unwrap();
    assert_eq!(wb, WriteBlob::new(1, 9));
    let rb = decode::<ReadBlob>(br#"{"id":1,"most":4096,"timeoutMs":1000}"#).unwrap();
    assert_eq!(rb, ReadBlob::new(1, 4096, 1000));
    assert!(decode::<Read>(br#"{"id":1,"most":2,"timeoutMs":null}"#).is_err());
    assert!(decode::<Got>(br#"{"data":""}"#).is_err());
    assert!(decode::<Kept>(br#"{"blob":1,"size":2}"#).is_err());
    assert!(decode::<Close>(b"{}").is_err());
}

#[test]
fn address_parsing_normalizes_local_pipes_and_rejects_remote_or_device_paths() {
    assert_eq!(
        parse_address(r"\\.\pipe\docker_engine").unwrap(),
        Address::NamedPipe(r"\\.\pipe\docker_engine".into())
    );
    assert_eq!(
        parse_address("//./PIPE/sub/name").unwrap(),
        Address::NamedPipe(r"\\.\pipe\sub\name".into())
    );
    assert_eq!(
        parse_address("/tmp/app.sock").unwrap(),
        Address::UnixSocket("/tmp/app.sock".into())
    );
    let long_unix = format!("/tmp/{}", "a".repeat(MAX_UNIX_PATH_BYTES));
    let long_pipe = format!(r"\\.\pipe\{}", "a".repeat(MAX_PIPE_NAME_CHARS));
    for bad in [
        "",
        "relative.sock",
        "/",
        "/tmp/app.sock/",
        "/tmp//app.sock",
        "/tmp/../etc/passwd",
        "/tmp/./a.sock",
        "/tmp/a\0b.sock",
        "/tmp/a\nb.sock",
        r"\\.\PhysicalDrive0",
        r"\\.\COM1",
        r"\\.\pipe\",
        r"\\.\pipe\a\\b",
        r"\\.\pipe\a\..\b",
        r"\\.\pipe\a*",
        r"\\server\pipe\foo",
        r"\\?\pipe\foo",
        "//server/pipe/foo",
        "C:/tmp/app.sock",
        "http://127.0.0.1:8080",
        long_unix.as_str(),
        long_pipe.as_str(),
    ] {
        assert!(parse_address(bad).unwrap_err().is(Failure::BAD_PARAMS), "{bad:?}");
    }
}

#[test]
fn bounds_check_rejects_zero_and_oversized_values() {
    for ms in [0, MAX_WAIT_MS + 1] {
        assert!(Open::new("/tmp/a.sock", ms).validate().is_err());
        assert!(Read::new(1, 1, ms).validate().is_err());
        assert!(ReadBlob::new(1, 1, ms).validate().is_err());
    }
    for most in [0, MAX_READ + 1] {
        assert!(Read::new(1, most, 1).validate().is_err());
    }
    for most in [0, MAX_BLOB + 1] {
        assert!(ReadBlob::new(1, most, 1).validate().is_err());
        assert!(WriteBlob::new(1, 1).with_length(Some(most)).validate().is_err());
    }
    assert!(Write::new(1, Bytes::default()).validate().is_err());
    assert!(Write::new(1, Bytes(vec![0; MAX_WRITE + 1])).validate().is_err());
    assert!(Write::new(1, Bytes(vec![0; MAX_WRITE])).validate().is_ok());
    assert!(ReadBlob::new(1, MAX_BLOB, MAX_WAIT_MS).validate().is_ok());
    assert!(WriteBlob::new(1, 1).with_length(Some(MAX_BLOB)).validate().is_ok());
}

#[test]
fn fake_ipc_covers_same_user_blobs_unsupported_and_release() {
    let blobs = Arc::new(FakeBlob::default());
    let fake = Arc::new(FakeIpc::keeping(blobs.clone()));
    fake.serve("//./pipe/demo", Bytes::default(), false);
    fake.serve_other_user("/tmp/other.sock", Bytes(b"hi".to_vec()), true);
    fake.refuse("/tmp/no.sock", Error::unsupported("not on this system").into());
    let ipc = IpcV1::proxy(IpcV1::serve(fake.clone()));
    let me = || caller("a");

    assert_eq!(now(ipc.open(me(), Open::new("/tmp/no.sock", 100))).unwrap_err(), "unsupported");
    assert_eq!(now(ipc.open(me(), Open::new("/tmp/other.sock", 100))).unwrap_err(), "protected");
    let other_id = now(ipc.open(me(), Open::new("/tmp/other.sock", 100).with_same_user(false))).unwrap().id;
    let exact = now(ipc.read_blob(me(), ReadBlob::new(other_id, 2, 100))).unwrap();
    assert!(!exact.end && exact.size == 2);
    assert_eq!(now(blobs.read(me(), BlobRead::new(exact.blob))).unwrap().0, b"hi");
    let eof_blob = now(ipc.read_blob(me(), ReadBlob::new(other_id, 64, 100))).unwrap();
    assert!(eof_blob.end && eof_blob.size == 0);
    assert_eq!(now(ipc.read(me(), Read::new(other_id, 4, 100))).unwrap_err(), "gone");

    let other_id2 = now(ipc.open(me(), Open::new("/tmp/other.sock", 100).with_same_user(false))).unwrap().id;
    let kept = now(ipc.read_blob(me(), ReadBlob::new(other_id2, 64, 100))).unwrap();
    assert!(kept.end && kept.size == 2);
    assert_eq!(now(blobs.read(me(), BlobRead::new(kept.blob))).unwrap().0, b"hi");

    let id = now(ipc.open(me(), Open::new(r"\\.\pipe\demo", 100))).unwrap().id;
    let blob = blobs.put("a", b"abcdef".to_vec());
    now(ipc.write_blob(me(), WriteBlob::new(id, blob).with_offset(1).with_length(Some(4)))).unwrap();
    assert_eq!(fake.take_writes(), [Write::new(id, Bytes(b"bcde".to_vec()))]);
    assert_eq!(now(ipc.read(me(), Read::new(id, 4, 100))).unwrap_err(), "timeout");
    fake.send(id, Bytes(b"ok".to_vec()), true).unwrap();
    assert_eq!(now(ipc.read(me(), Read::new(id, 4, 100))).unwrap().data.0, b"ok");
    assert!(now(ipc.read(me(), Read::new(id, 4, 100))).unwrap().end);
    assert_eq!(now(ipc.read(me(), Read::new(id, 4, 100))).unwrap_err(), "gone");

    for _ in 0..MAX_OPEN {
        now(ipc.open(me(), Open::new(r"\\.\pipe\demo", 100))).unwrap();
    }
    assert_eq!(now(ipc.open(me(), Open::new(r"\\.\pipe\demo", 100))).unwrap_err(), "busy");
    let other_plugin = now(ipc.open(caller("b"), Open::new(r"\\.\pipe\demo", 100))).unwrap().id;
    fake.release("a");
    assert_eq!(fake.open_count(), 1);
    now(ipc.close(caller("b"), Close::new(other_plugin))).unwrap();
    assert_eq!(fake.open_count(), 0);
}
