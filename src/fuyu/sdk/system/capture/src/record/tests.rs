use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use fuyu_api::{Caller, Failure};

use super::*;
use crate::screen::Rect;

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fake service answers immediately"),
    }
}

fn caller(plugin: &str) -> Caller {
    Caller::of(&Arc::from(plugin))
}

#[test]
fn start_pause_advance_and_stop_produce_mp4_blob_with_elapsed_duration() {
    let fake = FakeScreenRecord::default();
    let who = caller("@test/recorder");
    let req = Start::new(Target::Region(Rect::new(10, 20, 1921, 1081)))
        .with_fps(Some(60))
        .with_system_audio(true)
        .with_max_seconds(Some(120));

    let started = now(fake.start(who.clone(), req)).expect("started");
    assert_eq!(started.id, 1);
    assert_eq!((started.width, started.height), (1920, 1080));
    assert_eq!(started.fps, 60);
    assert!(started.system_audio);
    assert_eq!(started.max_seconds, 120);

    let duplicate = now(fake.start(
        who.clone(),
        Start::new(Target::Window("42".to_owned())),
    ));
    assert_eq!(duplicate.expect_err("busy").code, "busy");

    assert_eq!(
        fake.advance(started.id, 1_500),
        Some(Progress::new(started.id, 1_500, false))
    );
    let paused = now(fake.pause(who.clone(), Pause::new(started.id, true))).expect("paused");
    assert!(paused.paused);
    assert_eq!(paused.elapsed_ms, 1_500);

    assert_eq!(
        fake.advance(started.id, 2_000),
        Some(Progress::new(started.id, 1_500, true))
    );
    let resumed = now(fake.pause(who.clone(), Pause::new(started.id, false))).expect("resumed");
    assert!(!resumed.paused);
    fake.advance(started.id, 500);

    let status = now(fake.status(who.clone(), ())).expect("status");
    assert_eq!(status, Some(Progress::new(started.id, 2_000, false)));

    let recorded = now(fake.stop(who.clone(), Stop::new(started.id))).expect("stopped");
    assert_eq!(recorded.id, started.id);
    assert_eq!(recorded.blob, 1);
    assert_eq!(recorded.duration_ms, 2_000);
    assert_eq!((recorded.width, recorded.height), (1920, 1080));
    assert!(recorded.system_audio);
    assert_eq!(recorded.reason, StopReason::Requested);
    assert_eq!(now(fake.status(who, ())).expect("idle"), None);
}

#[test]
fn unsupported_platform_and_unsupported_system_audio_fail_explicitly() {
    let fake = FakeScreenRecord::default();
    let who = caller("@test/recorder");

    fake.set_unsupported(true);
    let err = now(fake.start(
        who.clone(),
        Start::new(Target::Window("100".to_owned())),
    ))
    .expect_err("unsupported");
    assert_eq!(err.code, Failure::UNSUPPORTED);

    fake.set_unsupported(false);
    fake.set_system_audio_unsupported(true);
    let audio_err = now(fake.start(
        who.clone(),
        Start::new(Target::Window("100".to_owned())).with_system_audio(true),
    ))
    .expect_err("system audio unsupported");
    assert_eq!(audio_err.code, Failure::UNSUPPORTED);

    let silent = now(fake.start(
        who.clone(),
        Start::new(Target::Window("100".to_owned())),
    ))
    .expect("video-only succeeds");
    assert!(!silent.system_audio);
    assert_eq!(now(fake.cancel(who, Cancel::new(silent.id))), Ok(true));
}

#[test]
fn disabling_plugin_mid_recording_releases_only_its_sessions() {
    let fake = FakeScreenRecord::default();
    let first = caller("@test/one");
    let second = caller("@test/two");

    let s1 = now(fake.start(
        first.clone(),
        Start::new(Target::Window("1".to_owned())),
    ))
    .expect("first started");
    let s2 = now(fake.start(
        second.clone(),
        Start::new(Target::Window("2".to_owned())),
    ))
    .expect("second started");

    fake.release("@test/one");
    assert_eq!(fake.active(), vec![s2.id]);
    assert_eq!(
        now(fake.stop(first, Stop::new(s1.id)))
            .expect_err("released")
            .code,
        Failure::NOT_FOUND
    );
    let rec2 = now(fake.stop(second, Stop::new(s2.id))).expect("second still stops");
    assert_eq!(rec2.id, s2.id);
}

#[test]
fn unknown_stop_reason_deserializes_to_unknown() {
    let decoded: StopReason =
        fuyu_api::decode(b"\"future-stop-reason\"").expect("forward-compatible enum");
    assert_eq!(decoded, StopReason::Unknown);
}
