use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_system_base::{
    Bytes, Caller, Content, Contract, Failure,
    blob::{self, Blob, FakeBlob, Id, PIECE},
    pieces::{each_utf8, read_utf8},
    timer::{FakeTimer, Pace, TURN_BYTES, TimerV1},
};

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("fake did not answer"),
    }
}

#[test]
fn common_byte_reader_respects_limits_and_releases_both_owned_blobs_on_failure() {
    let blobs = FakeBlob::default();
    let bytes = Bytes::from_base64("AP8=").unwrap();
    assert_eq!(bytes.base64(), "AP8=");
    assert_eq!(bytes.0, [0, 255]);
    assert!(Bytes::from_base64("!").is_err());
    let inline = Content::Bytes(bytes);
    assert!(now(inline.read_bytes(&blobs, 1)).unwrap_err().is(Failure::TOO_LARGE));
    let first = blobs.put("", vec![3; PIECE as usize + 1]);
    let second = blobs.put("", vec![1]);
    assert_eq!(now(Content::Blob(first).read_bytes(&blobs, PIECE + 1)).unwrap().0.len(), PIECE as usize + 1);
    let read = Content::Blob(first).read_bytes(&blobs, PIECE);
    let failed = now(blob::with_owned(&blobs, [first, first, second], read)).unwrap_err();
    assert!(failed.is(Failure::TOO_LARGE));
    for id in [first, second] {
        assert!(now(blobs.size(Caller::default(), Id::new(id))).is_err());
    }
}

#[test]
fn utf8_chunks_can_split_characters_but_never_exceed_the_file_limit() {
    let data = "a浮屿".as_bytes();
    let read = |offset: u64, _: u64| {
        let byte = data[offset as usize];
        std::future::ready(Ok((Content::Bytes(Bytes(vec![byte])), data.len() as u64)))
    };
    assert_eq!(now(read_utf8(7, read)).unwrap(), "a浮屿");
    let mut delivered = Vec::new();
    let fail = each_utf8(6, read, |part| {
        delivered.push(part.to_owned());
        Ok(())
    });
    assert!(now(fail).unwrap_err().is(Failure::TOO_LARGE));
    assert!(delivered.is_empty());
    for bytes in [vec![], vec![0xff], vec![0xe6]] {
        let bad = |_, _| std::future::ready(Ok((Content::Bytes(Bytes(bytes.clone())), 1)));
        assert!(now(read_utf8(7, bad)).unwrap_err().is(Failure::BAD_RESULT));
    }
}

#[test]
fn the_static_timer_client_can_yield_without_a_timer_adapter() {
    let fake = Arc::new(FakeTimer::default());
    let timer = fuyu_api::Client::<TimerV1>::new(TimerV1::serve(fake.clone()));
    let mut pace = Pace::with_wait(timer);
    now(pace.spend(TURN_BYTES));
    assert_eq!(fake.waits(), [0]);
}
