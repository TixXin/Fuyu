use fuyu_api::{Json, decode, encode};
use fuyu_system_base::{Caller, timer::{After, At, FakeTimer, Notice, Timer}};

#[test]
fn a_timer_can_grow_without_changing_existing_callers() {
    let plain = At::new("ring".into(), 10);
    assert!(plain.notice.is_none());
    let clock = plain.with_notice(Some(Notice::new("Hello".into())));
    let json: Json = decode(&encode(&clock).unwrap()).unwrap();
    assert_eq!(json["atMs"], 10);
    assert_eq!(json["notice"]["title"], "Hello");
    assert!(json["notice"].get("volume").is_none());
    let old: Notice = decode(br#"{"title":"old","sound":"complete","repeat":1}"#).unwrap();
    assert_eq!((old.volume, old.fade_in_ms), (None, 0));
    for volume in [0.0, 0.35, 1.0] {
        let notice = old.clone().with_volume(Some(volume)).with_fade_in_ms(20_000);
        let body = encode(&notice).unwrap();
        assert_eq!(decode::<Json>(&body).unwrap()["fadeInMs"], 20_000);
        assert_eq!(decode::<Notice>(&body).unwrap(), notice);
    }
}

#[test]
fn invalid_levels_cannot_round_trip_as_full_volume() {
    for level in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let notice = Notice::new("tea".into()).with_sound(Some("ack".into())).with_volume(Some(level));
        let request = After::new("tea".into(), 100).with_notice(Some(notice));
        assert!(encode(&request).and_then(|body| decode::<After>(&body)).is_err());
    }
    for bad in [r#"{"volume":null}"#, r#"{"fadeInMs":-1}"#, r#"{"fadeInMs":4294967296}"#] {
        assert!(decode::<Notice>(bad.as_bytes()).is_err());
    }
}

#[test]
fn fake_timer_keeps_the_notice_until_replaced_or_cancelled() {
    let timer = FakeTimer::default();
    let caller = Caller::default();
    let notice = Notice::new("tea".into()).with_volume(Some(0.35)).with_fade_in_ms(20_000);
    let request = After::new("tea".into(), 100).with_notice(Some(notice.clone()));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    let mut call = timer.after(caller.clone(), request);
    assert!(matches!(call.as_mut().poll(&mut cx), std::task::Poll::Ready(Ok(()))));
    assert_eq!(timer.notice("tea"), Some(notice));
    let mut call = timer.at(caller, At::new("tea".into(), 200));
    assert!(matches!(call.as_mut().poll(&mut cx), std::task::Poll::Ready(Ok(()))));
    assert_eq!(timer.notice("tea"), None);
}
