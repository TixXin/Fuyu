use fuyu_api::{Caller, decode, encode};
use fuyu_system_sound::audio::{Audio, FakeAudio, Play, Stop};

#[test]
fn fade_is_optional_and_belongs_only_to_the_requested_sound() {
    let plain: Play = decode(br#"{"id":"tea","path":"fuyu:ack"}"#).unwrap();
    assert_eq!(plain, Play::new("tea".into(), "fuyu:ack".into()));
    assert_eq!((plain.volume, plain.fade_in_ms), (1.0, 0));
    let fade = plain.with_looping(true).with_volume(0.35).with_fade_in_ms(20_000);
    let back: Play = decode(&encode(&fade).unwrap()).unwrap();
    assert_eq!(back, fade);
    let fake = FakeAudio::default();
    drop(fake.play(Caller::default(), back));
    assert_eq!(fake.request("tea"), Some(fade));
    drop(fake.stop(Caller::default(), Stop::new("tea".into())));
    assert!(fake.request("tea").is_none());
}
