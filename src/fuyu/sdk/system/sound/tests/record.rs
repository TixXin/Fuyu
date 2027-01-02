use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure, decode, encode};
use fuyu_system_sound::record::{
    AudioRecord, Cancel, DEFAULT_MAX_SECONDS, Ended, FakeAudioRecord, Level, MAX_SECONDS,
    PERMISSION, Recorded, SAMPLE_RATE, Start, Stop, StopReason,
};

fn ready<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fake audio record future must be ready"),
    }
}

#[test]
fn types_round_trip_and_unknown_reason_falls_back() {
    let start: Start = decode(b"{}").unwrap();
    assert_eq!(start, Start::new());
    let limited = Start::new().with_max_seconds(Some(60));
    assert_eq!(decode::<Start>(&encode(&limited).unwrap()).unwrap(), limited);

    let level = Level::new(7, 0.42, 0.88, 1250);
    let level_text = String::from_utf8(encode(&level).unwrap()).unwrap();
    assert!(level_text.contains(r#""elapsedMs":1250"#), "{level_text}");
    assert_eq!(decode::<Level>(level_text.as_bytes()).unwrap(), level);

    let recorded = Recorded::new(7, 9, 32_044, 1_000, SAMPLE_RATE, 1, StopReason::Sleep);
    let ended = Ended::new(7, StopReason::Sleep).with_recorded(Some(recorded));
    assert_eq!(decode::<Ended>(&encode(&ended).unwrap()).unwrap(), ended);
    assert_eq!(decode::<StopReason>(br#""future-stop""#).unwrap(), StopReason::Unknown);
}

#[test]
fn fake_covers_success_cancel_unsupported_permission_and_release() {
    let fake = FakeAudioRecord::default();
    let plugin = Caller::of(&Arc::from("@test/mic"));
    let other = Caller::of(&Arc::from("@test/other"));

    let bad = ready(fake.start(plugin.clone(), Start::new().with_max_seconds(Some(0))));
    assert_eq!(bad.unwrap_err().code, Failure::BAD_PARAMS);
    let too_long = ready(fake.start(
        plugin.clone(),
        Start::new().with_max_seconds(Some(MAX_SECONDS + 1)),
    ));
    assert_eq!(too_long.unwrap_err().code, Failure::BAD_PARAMS);

    fake.set_unsupported(true);
    assert_eq!(
        ready(fake.start(plugin.clone(), Start::new())).unwrap_err().code,
        Failure::UNSUPPORTED
    );
    fake.set_permission_denied(true);
    let denied = ready(fake.start(plugin.clone(), Start::new())).unwrap_err();
    assert_eq!(denied.code, "os-permission");
    assert_eq!(denied.permission.as_deref(), Some(PERMISSION));
    fake.fail_start(None);

    let started = ready(fake.start(plugin.clone(), Start::new())).unwrap();
    assert_eq!(started.max_seconds, DEFAULT_MAX_SECONDS);
    assert_eq!(
        ready(fake.start(plugin.clone(), Start::new())).unwrap_err().code,
        "busy"
    );
    assert_eq!(
        ready(fake.stop(other.clone(), Stop::new(started.id))).unwrap_err().code,
        Failure::NOT_FOUND
    );
    fake.set_recorded(42, 64_044, 2_000);
    let recorded = ready(fake.stop(plugin.clone(), Stop::new(started.id))).unwrap();
    assert_eq!((recorded.blob, recorded.size, recorded.duration_ms), (42, 64_044, 2_000));
    assert_eq!(recorded.reason, StopReason::Requested);
    assert!(fake.active().is_empty());

    let second = ready(fake.start(plugin.clone(), Start::new())).unwrap();
    assert!(ready(fake.cancel(plugin.clone(), Cancel::new(second.id))).unwrap());
    assert!(!ready(fake.cancel(plugin.clone(), Cancel::new(second.id))).unwrap());
    assert_eq!(fake.cancelled(), [second.id]);

    let third = ready(fake.start(plugin.clone(), Start::new())).unwrap();
    let ended = fake.finish(third.id, StopReason::MaxDuration).unwrap();
    assert_eq!(ended.reason, StopReason::MaxDuration);
    assert_eq!(
        ready(fake.stop(plugin.clone(), Stop::new(third.id))).unwrap().reason,
        StopReason::MaxDuration
    );

    let fourth = ready(fake.start(plugin.clone(), Start::new())).unwrap();
    fake.release("@test/mic");
    assert!(fake.active().is_empty());
    assert_eq!(
        ready(fake.stop(plugin, Stop::new(fourth.id))).unwrap_err().code,
        Failure::NOT_FOUND
    );
}
