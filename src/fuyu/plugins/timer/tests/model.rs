use timer::model::{EXTEND_MS, MAX_MS, Timer, clock_text, parse_duration, remember, shown};

#[test]
fn durations_are_read_the_way_the_old_island_read_them() {
    let cases = [
        ("10", 600_000),
        ("2.5", 150_000),
        ("10m", 600_000),
        ("1h30m", 5_400_000),
        ("90s", 90_000),
        ("1:30", 90_000),
        ("1:00:00", 3_600_000),
        ("10 分钟", 600_000),
        ("1小时30分", 5_400_000),
        ("1H 5 Min", 3_900_000),
        ("24h", MAX_MS),
    ];
    for (written, ms) in cases {
        assert_eq!(parse_duration(written), Some(ms), "{written}");
    }
    for written in ["", "0", "0.5s", "25h", "1:60", "1:00:60", "1234:00", "abc", "10x", "1h 30", "-5", "1..5m", "5m!", ":30"] {
        assert_eq!(parse_duration(written), None, "{written}");
    }
}

#[test]
fn time_stops_counting_while_paused_and_goes_on_after() {
    let mut timer = Timer::countdown("a".into(), 60_000, 1_000);
    timer.pause(11_000);
    assert_eq!(timer.remaining(100_000), 50_000);
    timer.resume(100_000);
    assert_eq!(timer.remaining(120_000), 30_000);
    timer.extend(120_000);
    assert_eq!(timer.remaining(120_000), EXTEND_MS);

    timer.ring();
    timer.resume(200_000);
    assert_eq!((timer.ringing, timer.running_since), (true, None));
    timer.extend(200_000);
    assert_eq!((timer.ringing, timer.remaining(200_000)), (false, EXTEND_MS));
}

#[test]
fn the_bar_shows_a_ringing_one_then_the_next_to_end_then_a_stopwatch() {
    let watch = Timer::stopwatch("s".into(), 0);
    let long = Timer::countdown("long".into(), 600_000, 0);
    let soon = Timer::countdown("soon".into(), 60_000, 0);
    let mut timers = vec![watch, long, soon];
    assert_eq!(shown(&timers, 1_000).unwrap().id, "soon");
    timers[1].ring();
    assert_eq!(shown(&timers, 1_000).unwrap().id, "long");
    timers.truncate(1);
    assert_eq!(shown(&timers, 1_000).unwrap().id, "s");
}

#[test]
fn recent_lengths_keep_whole_minutes_newest_first() {
    let mut recents = vec![];
    for ms in [60_000, 90_000, 30_000, 120_000, 60_000, 180_000, 240_000, 300_000] {
        remember(&mut recents, ms);
    }
    assert_eq!(recents, [5, 4, 3, 1]);
    assert_eq!([clock_text(90_000), clock_text(500), clock_text(3_661_000)], ["01:30", "00:01", "1:01:01"]);
}
