use super::super::{Reported, retry::Retry, timeline::Clock, *};
use std::time::Instant;

const START: i64 = 1_800_000_000_000;

fn at(position_ms: u64, at_ms: i64) -> Option<Reported> {
    Some(Reported {
        position_ms,
        duration_ms: 200_000,
        at_ms: Some(START + at_ms),
    })
}

fn shown(
    clock: &mut Clock,
    told: Option<Reported>,
    playing: bool,
    after_ms: i64,
) -> Option<(u64, i64)> {
    clock
        .hear(told, playing, 1.0, false, START + after_ms)
        .map(|timeline| (timeline.position_ms, timeline.at_ms - START))
}

#[test]
fn a_player_that_reports_its_position_all_the_time_changes_nothing() {
    let mut clock = Clock::default();
    assert_eq!(shown(&mut clock, at(0, 0), true, 0), Some((0, 0)));
    for second in 1..=60 {
        let drift = if second % 2 == 0 { 400 } else { 0 };
        let told = at(second * 1_000 - drift, second as i64 * 1_000);
        assert_eq!(
            shown(&mut clock, told, true, second as i64 * 1_000 + 20),
            Some((0, 0))
        );
    }
}

#[test]
fn a_jump_forward_or_back_is_passed_on() {
    let mut clock = Clock::default();
    shown(&mut clock, at(10_000, 0), true, 0);
    assert_eq!(
        shown(&mut clock, at(16_199, 5_000), true, 5_000),
        Some((10_000, 0))
    );
    assert_eq!(
        shown(&mut clock, at(90_000, 6_000), true, 6_000),
        Some((90_000, 6_000))
    );
    assert_eq!(
        shown(&mut clock, at(5_000, 7_000), true, 7_000),
        Some((5_000, 7_000))
    );
}

#[test]
fn a_slow_drift_is_corrected_once_it_adds_up() {
    let mut clock = Clock::default();
    shown(&mut clock, at(0, 0), true, 0);
    let mut changes = 0;
    let mut last = Some((0, 0));
    for second in 1..=30u64 {
        let now = second as i64 * 1_000;
        let next = shown(&mut clock, at(second * 900, now), true, now);
        changes += usize::from(next != last);
        last = next;
    }
    assert_eq!(changes, 2);
}

#[test]
fn a_pause_keeps_the_place_when_the_player_reports_no_new_one() {
    let mut clock = Clock::default();
    shown(&mut clock, at(10_000, 0), true, 0);
    assert_eq!(
        shown(&mut clock, at(10_000, 0), false, 8_000),
        Some((18_000, 8_000))
    );
    assert_eq!(
        shown(&mut clock, at(18_100, 8_000), false, 8_050),
        Some((18_000, 8_000))
    );
    assert_eq!(
        shown(&mut clock, at(18_100, 8_000), true, 60_000),
        Some((18_000, 60_000))
    );
}

#[test]
fn another_speed_starts_from_the_place_it_was_at() {
    let mut clock = Clock::default();
    shown(&mut clock, at(10_000, 0), true, 0);
    let faster = clock.hear(at(10_000, 0), true, 2.0, false, START + 20_000);
    let faster = faster.expect("a timeline");
    assert_eq!((faster.position_ms, faster.rate), (30_000, 2.0));
    let odd = Clock::default().hear(at(0, 0), true, f64::NAN, false, START);
    assert_eq!(odd.map(|timeline| timeline.rate), Some(1.0));
}

#[test]
fn a_player_with_a_useless_clock_is_taken_at_the_moment_it_reports() {
    let mut clock = Clock::default();
    assert_eq!(shown(&mut clock, at(0, 90_000), true, 100), Some((0, 100)));
    let mut clock = Clock::default();
    shown(&mut clock, at(1_000, 0), true, 0);
    assert_eq!(
        shown(&mut clock, at(6_000, 0), true, 5_000),
        Some((1_000, 0))
    );
    assert_eq!(
        shown(&mut clock, at(50_000, 0), true, 6_000),
        Some((50_000, 6_000))
    );
    let silent = Some(Reported {
        position_ms: 3_000,
        duration_ms: 0,
        at_ms: None,
    });
    let mut clock = Clock::default();
    assert_eq!(shown(&mut clock, silent, true, 7_000), Some((3_000, 7_000)));
    assert_eq!(shown(&mut clock, silent, true, 9_000), Some((3_000, 7_000)));
    assert_eq!(shown(&mut clock, None, true, 9_000), None);
}

#[test]
fn a_new_song_takes_the_reported_place_even_when_it_is_close() {
    let mut clock = Clock::default();
    shown(&mut clock, at(500, 0), true, 0);
    let next = clock.hear(at(0, 400), true, 1.0, true, START + 400);
    assert_eq!(next.map(|timeline| timeline.position_ms), Some(0));
}

#[test]
fn retries_wait_longer_each_time_and_start_over_after_a_steady_connection() {
    let mut retry = Retry::new(&Pace::default());
    let mut now = Instant::now();
    assert!(retry.ready(now));
    let waits: Vec<u64> = (0..8)
        .map(|_| {
            let wait = retry.failed(now);
            assert!(!retry.ready(now));
            now += wait;
            assert!(retry.ready(now));
            wait.as_secs()
        })
        .collect();
    assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
    retry.connected(now);
    now += Duration::from_secs(29);
    assert_eq!(retry.failed(now).as_secs(), 60);
    retry.connected(now);
    now += Duration::from_secs(30);
    assert_eq!(retry.failed(now).as_secs(), 1);
    assert_eq!(retry.failed(now).as_secs(), 2);
}
