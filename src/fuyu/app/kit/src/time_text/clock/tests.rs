use super::*;

const NOON: u64 = 1_785_000_000_000;

fn text(clock: &Clock, now: u64, lang: Lang) -> String {
    clock.read(now, lang, &TimeZone::UTC, false).text
}

fn next(clock: &Clock, now: u64) -> Option<u64> {
    clock.read(now, Lang::Zh, &TimeZone::UTC, false).next.map(|wait| u64::try_from(wait.as_millis()).unwrap())
}

#[test]
fn a_countdown_shows_a_second_until_it_is_really_over() {
    let clock = Clock::Countdown(90_000);
    assert_eq!(text(&clock, 0, Lang::Zh), "01:30");
    assert_eq!(text(&clock, 1, Lang::Zh), "01:30");
    assert_eq!(text(&clock, 1000, Lang::Zh), "01:29");
    assert_eq!(text(&clock, 89_999, Lang::Zh), "00:01");
    assert_eq!(text(&clock, 90_000, Lang::Zh), "00:00");
    assert_eq!(text(&clock, 99_000, Lang::Zh), "00:00");
}

#[test]
fn every_wake_lands_where_the_words_change() {
    for clock in [Clock::Countdown(200_000_000), Clock::Elapsed(0), Clock::Ago(0), Clock::Now { zone: None }] {
        let mut now = 1234;
        for _ in 0..400 {
            let Some(wait) = next(&clock, now) else { break };
            assert!(wait > 0, "{clock:?} at {now}");
            let shown = text(&clock, now, Lang::Zh);
            assert_eq!(text(&clock, now + wait - 1, Lang::Zh), shown, "{clock:?} at {now} wait {wait}");
            now += wait;
        }
    }
}

#[test]
fn a_long_countdown_reaches_its_end_and_stops() {
    let clock = Clock::Countdown(2 * DAY + 5);
    let (mut now, mut wakes) = (0, 0);
    while let Some(wait) = next(&clock, now) {
        now += wait;
        wakes += 1;
        assert!(wakes < 100_000);
    }
    assert_eq!(now, 2 * DAY + 5);
    assert!(wakes < 86_500, "{wakes}");
}

#[test]
fn time_that_has_gone_is_rounded_down() {
    let clock = Clock::Elapsed(10_000);
    assert_eq!(text(&clock, 5000, Lang::Zh), "00:00");
    assert_eq!(text(&clock, 10_999, Lang::Zh), "00:00");
    assert_eq!(text(&clock, 3_671_000, Lang::Zh), "1:01:01");
    assert_eq!(text(&Clock::Held(65_000), 0, Lang::Zh), "01:05");
    assert_eq!(text(&Clock::Held(3 * DAY + 4 * HOUR), 0, Lang::Zh), "3 天 4 小时");
    assert_eq!(text(&Clock::Held(3 * DAY), 0, Lang::En), "3d");
}

#[test]
fn how_long_ago_is_said_in_both_languages() {
    let ago = |gone: u64, lang| text(&Clock::Ago(NOON - gone), NOON, lang);
    assert_eq!(ago(0, Lang::Zh), "刚刚");
    assert_eq!(ago(5 * MINUTE, Lang::Zh), "5 分钟前");
    assert_eq!(ago(5 * MINUTE, Lang::En), "5m ago");
    assert_eq!(ago(3 * HOUR, Lang::En), "3h ago");
    assert_eq!(ago(2 * DAY, Lang::Zh), "2 天前");
    assert_eq!(ago(20 * DAY, Lang::Zh), "7月5日");
    assert_eq!(ago(20 * DAY, Lang::En), "Jul 5");
    assert_eq!(ago(400 * DAY, Lang::Zh), "2025年6月20日");
}

#[test]
fn a_moment_ahead_of_the_clock_is_just_now() {
    assert_eq!(text(&Clock::Ago(NOON + 9000), NOON, Lang::Zh), "刚刚");
    assert_eq!(next(&Clock::Ago(NOON + 9000), NOON), Some(MINUTE + 9000));
}

#[test]
fn clocks_follow_their_own_zone() {
    let zone = |name: &str| Clock::At { at: 0, zone: Some(name.to_owned().into()) };
    assert_eq!(text(&zone("Asia/Shanghai"), 0, Lang::Zh), "08:00");
    assert_eq!(text(&zone("UTC"), 0, Lang::Zh), "00:00");
    assert_eq!(text(&zone("Not/AZone"), 0, Lang::Zh), "00:00");
    assert_eq!(text(&Clock::At { at: u64::MAX, zone: None }, 0, Lang::Zh), "—");
}

#[test]
fn a_twelve_hour_face_counts_noon_and_midnight_as_twelve() {
    assert_eq!(face(0, 5, true, Lang::En), "12:05 AM");
    assert_eq!(face(11, 59, true, Lang::En), "11:59 AM");
    assert_eq!(face(12, 0, true, Lang::En), "12:00 PM");
    assert_eq!(face(23, 9, true, Lang::Zh), "下午 11:09");
    assert_eq!(face(9, 9, true, Lang::Zh), "上午 9:09");
    assert_eq!(face(9, 9, false, Lang::Zh), "09:09");
}

#[test]
fn only_words_that_depend_on_the_system_are_looked_at_again() {
    assert!(Clock::At { at: 0, zone: None }.follows_system(0));
    assert!(Clock::Now { zone: None }.follows_system(0));
    assert!(!Clock::Ago(0).follows_system(7 * DAY));
    assert!(!Clock::Ago(0).follows_system(DAY));
    assert!(!Clock::Countdown(DAY).follows_system(0));
    assert!(!Clock::Held(DAY).follows_system(0));
}
