use calendar::civil::{DAY_MS, HOUR_MS, MINUTE_MS, days_from_civil};
use calendar::ics::{Parsed, Reader, Reading, Window, account_tokens, parse};
use calendar::zone::built_in;
use fuyu_contracts_planner::calendar::Event;

const DEVICE: i32 = 480;

fn utc(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    days_from_civil(year, month, day) * DAY_MS + hour * HOUR_MS + minute * MINUTE_MS
}

fn reading(from: i64, to: i64, account: Option<&str>) -> Reading {
    Reading { window: Window { from, to }, offset: DEVICE, accounts: account.map(account_tokens).unwrap_or_default() }
}

fn between(text: &str, from: i64, to: i64) -> Vec<Event> {
    parse(text, reading(from, to, None)).events
}

fn starts(text: &str, from: i64, to: i64) -> Vec<i64> {
    between(text, from, to).iter().map(|event| event.start_ms).collect()
}

fn titles(text: &str, from: i64, to: i64) -> Vec<String> {
    between(text, from, to).into_iter().map(|event| event.title).collect()
}

const CALENDAR: &str = include_str!("samples/meetings.ics");

#[test]
fn reads_repeats_exceptions_and_moved_occurrences() {
    let events = between(CALENDAR, utc(2026, 11, 5, 16, 0), utc(2026, 11, 9, 16, 0));
    let summary: Vec<(&str, i64, i64)> = events.iter().map(|e| (e.title.as_str(), e.start_ms, e.end_ms)).collect();
    assert_eq!(
        summary,
        [
            ("1:1", utc(2026, 11, 9, 1, 0), utc(2026, 11, 9, 1, 30)),
            ("周会（改到下午）", utc(2026, 11, 9, 7, 0), utc(2026, 11, 9, 7, 30)),
        ]
    );
    assert_eq!(events[0].meeting_link.as_deref(), Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting"));
    let friday = between(CALENDAR, utc(2026, 11, 12, 16, 0), utc(2026, 11, 13, 16, 0));
    assert_eq!(friday.len(), 1);
    assert_eq!((friday[0].start_ms, friday[0].end_ms), (utc(2026, 11, 13, 2, 0), utc(2026, 11, 13, 3, 0)));
    assert_eq!(friday[0].location.as_deref(), Some("3 楼, 大会议室"));
    assert_eq!(friday[0].meeting_link.as_deref(), Some("https://meeting.tencent.com/dm/jvAnxAmrDfHt"));
    assert!(between(CALENDAR, utc(2027, 1, 3, 16, 0), utc(2027, 1, 8, 16, 0)).is_empty());
    assert_eq!(titles(CALENDAR, utc(2026, 11, 13, 2, 30), utc(2026, 11, 13, 16, 0)), ["周会"]);
}

#[test]
fn reading_in_small_pieces_gives_the_same_events() {
    let window = (utc(2026, 11, 1, 0, 0), utc(2026, 12, 1, 0, 0));
    let whole: Parsed = parse(CALENDAR, reading(window.0, window.1, None));
    let mut reader = Reader::new(reading(window.0, window.1, None));
    let mut rest = CALENDAR;
    while !rest.is_empty() {
        let mut at = rest.len().min(7);
        while !rest.is_char_boundary(at) {
            at += 1;
        }
        reader.push(&rest[..at]);
        rest = &rest[at..];
    }
    assert_eq!(reader.finish().events, whole.events);
    assert!(whole.is_calendar);
}

#[test]
fn keeps_all_day_events_on_their_dates() {
    let text = "BEGIN:VEVENT\nUID:a\nSUMMARY:国庆\nDTSTART;VALUE=DATE:20261001\nDTEND;VALUE=DATE:20261003\nEND:VEVENT\n";
    let events = between(text, utc(2026, 9, 30, 0, 0), utc(2026, 10, 5, 0, 0));
    assert_eq!((events[0].all_day, events[0].start_ms, events[0].end_ms), (true, utc(2026, 10, 1, 0, 0), utc(2026, 10, 3, 0, 0)));
    let one = "BEGIN:VEVENT\nUID:b\nSUMMARY:x\nDTSTART;VALUE=DATE:20261001\nEND:VEVENT\n";
    let events = between(one, utc(2026, 9, 30, 0, 0), utc(2026, 10, 5, 0, 0));
    assert_eq!(events[0].end_ms - events[0].start_ms, DAY_MS);
}

#[test]
fn reads_declines_and_free_time() {
    let text = include_str!("samples/attendees.ics");
    let flags = |account: Option<&str>| {
        parse(text, reading(utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0), account))
            .events
            .into_iter()
            .map(|e| (e.uid, e.declined, e.free))
            .collect::<Vec<_>>()
    };
    let expected = |rows: [(&str, bool, bool); 4]| rows.map(|(uid, declined, free)| (uid.to_owned(), declined, free)).to_vec();
    assert_eq!(
        flags(Some("Alice <alice@example.com>")),
        expected([("declined-me", true, false), ("other-declined", false, false), ("uuid-email", true, true), ("principal", false, false)])
    );
    assert!(flags(Some("u_abc123")).contains(&("principal".to_owned(), true, false)));
    assert!(flags(None).contains(&("declined-me".to_owned(), false, false)));
    assert!(flags(None).contains(&("uuid-email".to_owned(), true, true)));
    assert_eq!(parse(text, reading(0, i64::MAX / 4, None)).name.as_deref(), Some("工程排期"));
    assert!(!account_tokens("张三的邮箱").is_empty());
}

#[test]
fn reads_outlook_zone_names_without_a_zone_block() {
    for (name, hour) in [("SE Asia Standard Time", 2), ("Arabian Standard Time", 5), ("Russian Standard Time", 6), ("E. Australia Standard Time", 23)] {
        let text = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID=\"{name}\":20261110T090000\nDURATION:PT30M\nEND:VEVENT\n");
        let day = if hour == 23 { 9 } else { 10 };
        assert_eq!(starts(&text, utc(2026, 11, 8, 0, 0), utc(2026, 11, 12, 0, 0)), [utc(2026, 11, day, hour, 0)], "{name}");
    }
    assert!(built_in("China Standard Time").is_some());
    assert!(built_in("Nowhere/Special").is_none());
    let pathed = "BEGIN:VEVENT\nUID:a\nDTSTART;TZID=/freeassociation.sourceforge.net/Tzfile/Europe/Berlin:20260710T090000\nEND:VEVENT\n";
    assert_eq!(starts(pathed, utc(2026, 7, 1, 0, 0), utc(2026, 8, 1, 0, 0)), [utc(2026, 7, 10, 7, 0)]);
}

#[test]
fn follows_the_zone_block_of_the_file() {
    let text = include_str!("samples/zoned.ics");
    assert_eq!(
        starts(text, utc(2026, 1, 1, 0, 0), utc(2027, 1, 1, 0, 0)),
        [utc(2026, 3, 1, 14, 0), utc(2026, 3, 8, 13, 0), utc(2026, 3, 15, 13, 0)]
    );
}

#[test]
fn ends_a_repeat_on_the_last_day_of_its_own_zone() {
    let weekly = |zone: &str, start: &str, until: &str| {
        format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID={zone}:{start}\nDURATION:PT30M\nRRULE:FREQ=WEEKLY;UNTIL={until}\nEND:VEVENT\n")
    };
    let (from, to) = (utc(2026, 11, 28, 0, 0), utc(2026, 12, 20, 0, 0));
    let evening = weekly("Pacific/Honolulu", "20261109T210000", "20261130");
    assert_eq!(starts(&evening, from, to), [utc(2026, 12, 1, 7, 0)]);
    let floating = weekly("Pacific/Honolulu", "20261109T210000", "20261130T210000");
    assert_eq!(starts(&floating, from, to), [utc(2026, 12, 1, 7, 0)]);
    let early = weekly("Pacific/Kiritimati", "20261110T010000", "20261130");
    assert!(starts(&early, from, to).is_empty());
    let exact = weekly("Pacific/Honolulu", "20261109T210000", "20261201T065959Z");
    assert!(starts(&exact, from, to).is_empty());
}

#[test]
fn includes_the_last_day_of_an_all_day_repeat() {
    for value in ["20261110", "20261109T160000Z", "20261110T000000Z", "20261110T155959Z", "20261110T235959Z", "20261110T235959"] {
        let text = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;VALUE=DATE:20261108\nRRULE:FREQ=DAILY;UNTIL={value}\nEND:VEVENT\n");
        let days = starts(&text, utc(2026, 11, 1, 0, 0), utc(2026, 12, 1, 0, 0));
        assert_eq!(days.last(), Some(&utc(2026, 11, 10, 0, 0)), "{value}");
        assert_eq!(days.len(), 3, "{value}");
    }
}

#[test]
fn still_ends_when_the_last_moment_is_skipped_or_unreadable() {
    let days = |until: &str| {
        let text = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID=America/New_York:20260306T023000\nDURATION:PT30M\nRRULE:FREQ=DAILY;UNTIL={until}\nEND:VEVENT\n");
        starts(&text, utc(2026, 3, 1, 0, 0), utc(2026, 4, 1, 0, 0))
    };
    let first_two = [utc(2026, 3, 6, 7, 30), utc(2026, 3, 7, 7, 30)];
    for until in ["20260308T023000", "20260307T073000z", "20260307t073000Z"] {
        let found = days(until);
        assert_eq!(found[..2], first_two, "{until}");
        assert!(found.iter().all(|at| *at <= utc(2026, 3, 8, 7, 30)), "{until}: {found:?}");
    }
    for until in ["", "soon", "20260230", "2026-03-07"] {
        assert_eq!(days(until), first_two[..1], "{until}");
    }
}

#[test]
fn one_broken_event_does_not_take_the_others_with_it() {
    let (from, to) = (utc(2026, 11, 9, 0, 0), utc(2026, 11, 12, 0, 0));
    let after = "BEGIN:VEVENT\nUID:b\nSUMMARY:after\nDTSTART:20261110T030000Z\nEND:VEVENT\n";
    let open_alarm = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\nBEGIN:VALARM\nTRIGGER:-PT5M\nEND:VEVENT\n{after}");
    assert_eq!(titles(&open_alarm, from, to), ["first", "after"]);
    let never_ended = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\n{after}");
    assert_eq!(titles(&never_ended, from, to), ["first", "after"]);
    for ending in ["", "END:VCALENDAR\n", "BEGIN:VALARM\nTRIGGER:-PT5M\nEND:VCALENDAR\n"] {
        let last = format!("BEGIN:VCALENDAR\n{after}BEGIN:VEVENT\nUID:c\nSUMMARY:last\nDTSTART:20261110T040000Z\n{ending}");
        assert_eq!(titles(&last, from, to), ["after", "last"], "{ending}");
    }
    for length in ["P99999999999999D", "P99999999999999999999999D", "PT9223372036854775807S"] {
        let huge = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\nDURATION:{length}\nRRULE:FREQ=DAILY;COUNT=1\nEND:VEVENT\n{after}");
        assert_eq!(titles(&huge, from, to), ["first", "after"], "{length}");
    }
    assert!(between("not a calendar", from, to).is_empty());
}

#[test]
fn keeps_events_without_a_uid_apart() {
    let event = |title: &str, extra: &str| format!("BEGIN:VEVENT\nSUMMARY:{title}\nDTSTART:20261110T020000Z\nDURATION:PT30M\n{extra}END:VEVENT\n");
    let text = format!("{}{}", event("one", ""), event("two", "UID:\n"));
    let uids = || between(&text, utc(2026, 11, 9, 0, 0), utc(2026, 11, 12, 0, 0)).into_iter().map(|e| e.uid).collect::<Vec<_>>();
    let first = uids();
    assert!(first.len() == 2 && first[0] != first[1]);
    assert_eq!(first, uids());
}

#[test]
fn an_address_outside_ascii_does_not_stop_the_reading() {
    let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:周会\nDTSTART:20270115T090000Z\nATTENDEE;PARTSTAT=DECLINED;CN=张三:mailto:张三@例子.公司\nORGANIZER:mailto:é\nEND:VEVENT\nEND:VCALENDAR\n";
    let found = parse(text, reading(utc(2027, 1, 1, 0, 0), utc(2027, 2, 1, 0, 0), Some("me@example.com")));
    assert_eq!(found.events.len(), 1);
    assert!(!found.events[0].declined);
}
