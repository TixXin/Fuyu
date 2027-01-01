use super::*;

fn saved(rig: &Rig) -> serde_json::Value {
    serde_json::from_slice(&fs::read(rig.dir.join("timer.json")).unwrap()).unwrap()
}

#[test]
fn invalid_volume_does_not_replace_or_persist_a_timer() {
    let mut rig = Rig::new("timer-volume");
    rig.timer.after("a", after("keep", MINUTE).with_notice(notice("keep"))).unwrap();
    let before = saved(&rig);
    for level in [-0.01, 1.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let invalid = Some(Notice::new("bad".into()).with_volume(Some(level)));
        let at = rig.timer.at("a", at("keep", START).with_notice(invalid.clone()));
        let later = rig.timer.after("a", after("keep", 0).with_notice(invalid.clone()));
        let ensure = rig.timer.ensure("a", after("new", 0).with_notice(invalid));
        for failure in [at.unwrap_err(), later.unwrap_err(), ensure.unwrap_err()] {
            assert_eq!(failure.code, Code::Invalid);
        }
        assert_eq!(saved(&rig), before);
    }
    rig.restart();
    assert_eq!(rig.pass(MINUTE), ["a keep"]);
    assert_eq!(rig.shown.take(), ["show a keep keep"]);
}

#[test]
fn old_timers_keep_the_original_level_and_damaged_levels_do_not_get_louder() {
    let mut rig = Rig::new("timer-legacy-level");
    let old = serde_json::json!({
        "version": 1,
        "timers": [
            {"owner":"a", "id":"first", "kind":"at", "atMs":START, "notice":{"title":"old", "sound":"ack"}},
            {"owner":"a", "id":"second", "kind":"at", "atMs":START, "notice":{"title":"bad", "sound":"ack", "volume":2.0}}
        ]
    });
    fs::write(rig.dir.join("timer.json"), old.to_string()).unwrap();
    rig.restart();
    assert_eq!(rig.pass(0), ["a first", "a second"]);
    let data = saved(&rig);
    let first: Notice = serde_json::from_value(data["ringing"][0]["notice"].clone()).unwrap();
    assert_eq!((first.volume, first.fade_in_ms), (None, 0));
    assert_eq!(data["ringing"][1]["notice"]["volume"], 0.0);
}

#[test]
fn restart_and_snooze_preserve_the_whole_notice_including_silence() {
    for (id, volume) in [("rising", 0.35), ("silent", 0.0)] {
        let mut rig = Rig::new(id);
        let requested = notice("tea").unwrap().with_sound(Some("complete".into()))
            .with_volume(Some(volume)).with_fade_in_ms(20_000).with_repeat(0);
        rig.timer.after("a", after("tea", MINUTE).with_notice(Some(requested.clone()))).unwrap();
        rig.restart();
        assert_eq!(rig.pass(MINUTE), ["a tea"]);
        rig.restart();
        rig.timer.snooze("a", "tea", MINUTE as u64).unwrap();
        rig.restart();
        assert_eq!(rig.pass(MINUTE), ["a tea"]);
        let data = saved(&rig);
        let restored: Notice = serde_json::from_value(data["ringing"][0]["notice"].clone()).unwrap();
        assert_eq!(restored, requested);
    }
}
