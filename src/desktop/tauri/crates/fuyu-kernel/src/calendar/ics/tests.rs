use chrono::{TimeZone, Utc};

use super::*;

fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
}

fn ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
    utc(y, mo, d, h, mi).timestamp_millis()
}

const CALENDAR: &str = "BEGIN:VCALENDAR\r
VERSION:2.0\r
BEGIN:VEVENT\r
UID:weekly@example\r
SUMMARY:周会\r
DTSTART;TZID=Asia/Shanghai:20261102T100000\r
DTEND;TZID=Asia/Shanghai:20261102T110000\r
RRULE:FREQ=WEEKLY;BYDAY=MO,FR;UNTIL=20261231T000000Z\r
EXDATE;TZID=Asia/Shanghai:20261106T100000\r
LOCATION:3 楼\\, 大会议室\r
DESCRIPTION:腾讯会议：https://meeting.tencent.com/dm/jvAnx\r
 AmrDfHt\\n记得带电脑\r
BEGIN:VALARM\r
TRIGGER:-PT10M\r
DESCRIPTION:Reminder\r
END:VALARM\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:weekly@example\r
RECURRENCE-ID;TZID=Asia/Shanghai:20261109T100000\r
SUMMARY:周会（改到下午）\r
DTSTART;TZID=Asia/Shanghai:20261109T150000\r
DURATION:PT30M\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:outlook@example\r
SUMMARY:1:1\r
DTSTART;TZID=\"China Standard Time\":20261109T090000\r
DTEND;TZID=\"China Standard Time\":20261109T093000\r
URL:https://teams.microsoft.com/l/meetup-join/19%3ameeting\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:cancelled@example\r
SUMMARY:取消了\r
STATUS:CANCELLED\r
DTSTART:20261109T020000Z\r
DTEND:20261109T030000Z\r
END:VEVENT\r
END:VCALENDAR\r
";

#[test]
fn events_in_a_range_with_repeats_exceptions_and_moved_occurrences() {
    let events = events_between(CALENDAR, utc(2026, 11, 5, 16, 0), utc(2026, 11, 9, 16, 0));
    let summary: Vec<(&str, i64, i64)> = events.iter().map(|event| (event.title.as_str(), event.start_ms, event.end_ms)).collect();
    assert_eq!(
        summary,
        [
            ("1:1", ms(2026, 11, 9, 1, 0), ms(2026, 11, 9, 1, 30)),
            ("周会（改到下午）", ms(2026, 11, 9, 7, 0), ms(2026, 11, 9, 7, 30)),
        ]
    );
    assert_eq!(events[0].meeting_link.as_deref(), Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting"));

    let friday = events_between(CALENDAR, utc(2026, 11, 12, 16, 0), utc(2026, 11, 13, 16, 0));
    assert_eq!(friday.len(), 1);
    let weekly = &friday[0];
    assert_eq!((weekly.title.as_str(), weekly.start_ms, weekly.end_ms), ("周会", ms(2026, 11, 13, 2, 0), ms(2026, 11, 13, 3, 0)));
    assert_eq!(weekly.location.as_deref(), Some("3 楼, 大会议室"));
    assert_eq!(weekly.meeting_link.as_deref(), Some("https://meeting.tencent.com/dm/jvAnxAmrDfHt"));
    assert!(events_between(CALENDAR, utc(2027, 1, 3, 16, 0), utc(2027, 1, 8, 16, 0)).is_empty());
}

#[test]
fn an_event_already_running_at_the_range_start_is_included() {
    let running = events_between(CALENDAR, utc(2026, 11, 13, 2, 30), utc(2026, 11, 13, 16, 0));
    assert_eq!(running.iter().map(|event| event.title.as_str()).collect::<Vec<_>>(), ["周会"]);
}

#[test]
fn all_day_events_run_from_local_midnight_for_a_day() {
    let text = "BEGIN:VEVENT\nUID:a\nSUMMARY:国庆\nDTSTART;VALUE=DATE:20261001\nDTEND;VALUE=DATE:20261003\nEND:VEVENT\n";
    let events = events_between(text, utc(2026, 9, 30, 0, 0), utc(2026, 10, 5, 0, 0));
    let midnight = |d: u32| Tz::LOCAL.with_ymd_and_hms(2026, 10, d, 0, 0, 0).unwrap().timestamp_millis();
    assert_eq!((events[0].all_day, events[0].start_ms, events[0].end_ms), (true, midnight(1), midnight(3)));
    let one_day = "BEGIN:VEVENT\nUID:b\nSUMMARY:x\nDTSTART;VALUE=DATE:20261001\nEND:VEVENT\n";
    let events = events_between(one_day, utc(2026, 9, 30, 0, 0), utc(2026, 10, 5, 0, 0));
    assert_eq!(events[0].end_ms - events[0].start_ms, 86_400_000);
}

#[test]
fn zones_durations_and_escapes_are_read() {
    assert_eq!(zone(Some("China Standard Time")), Tz::Tz(chrono_tz::Asia::Shanghai));
    assert_eq!(zone(Some("/freeassociation.sourceforge.net/Tzfile/Europe/Berlin")), Tz::Tz(chrono_tz::Europe::Berlin));
    assert_eq!(zone(Some("Nowhere/Special")), Tz::LOCAL);
    assert_eq!(zone(None), Tz::LOCAL);
    assert_eq!(duration("PT1H30M"), Some(Duration::minutes(90)));
    assert_eq!(duration("P1DT2H"), Some(Duration::hours(26)));
    assert_eq!(duration("-PT15M"), Some(Duration::minutes(-15)));
    assert_eq!(duration("1H"), None);
    assert_eq!(unescape("a\\, b\\; c\\nd\\\\"), "a, b; c\nd\\");
    assert!(events_between("not a calendar", utc(2026, 1, 1, 0, 0), utc(2027, 1, 1, 0, 0)).is_empty());
}

#[test]
fn transparency_and_attendee_decline_status_are_parsed_with_and_without_account() {
    let existing = events_between(CALENDAR, utc(2026, 11, 5, 16, 0), utc(2026, 11, 9, 16, 0));
    assert!(existing.iter().all(|event| !event.declined && !event.free));

    let caldav_ics = "\
BEGIN:VCALENDAR\r
X-WR-CALNAME:工程排期\r
BEGIN:VEVENT\r
UID:declined-me@example\r
SUMMARY:我已拒绝的评审\r
DTSTART:20261110T020000Z\r
DTEND:20261110T030000Z\r
ATTENDEE;CN=\"Bob\";PARTSTAT=ACCEPTED:mailto:bob@example.com\r
ATTENDEE;CN=\"Smith; Alice\";PARTSTAT=DECLINED:MAILTO:Alice@Example.com\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:other-declined@example\r
SUMMARY:别人拒绝但我要参加\r
DTSTART:20261110T040000Z\r
DTEND:20261110T050000Z\r
ATTENDEE;PARTSTAT=ACCEPTED:mailto:alice@example.com\r
ATTENDEE;PARTSTAT=DECLINED:mailto:bob@example.com\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:uuid-email@example\r
SUMMARY:iCloud UUID 参会人\r
DTSTART:20261110T060000Z\r
DTEND:20261110T070000Z\r
TRANSP:transparent\r
ATTENDEE;CN=\"Alice\";EMAIL=alice@example.com;PARTSTAT=DECLINED:urn:uuid:1111-2222\r
END:VEVENT\r
BEGIN:VEVENT\r
UID:principal-id@example\r
SUMMARY:飞书账号匹配\r
DTSTART:20261110T080000Z\r
DTEND:20261110T090000Z\r
ATTENDEE;PARTSTAT=DECLINED:/principals/users/u_abc123/\r
END:VEVENT\r
END:VCALENDAR\r
";
    let for_alice = events_between_for(caldav_ics, utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0), Some("Alice <alice@example.com>"));
    let flags: Vec<(&str, bool, bool, &str)> =
        for_alice.iter().map(|e| (e.uid.as_str(), e.declined, e.free, e.calendar.as_str())).collect();
    assert_eq!(
        flags,
        [
            ("declined-me@example", true, false, "工程排期"),
            ("other-declined@example", false, false, "工程排期"),
            ("uuid-email@example", true, true, "工程排期"),
            ("principal-id@example", false, false, "工程排期"),
        ]
    );

    let for_feishu = events_between_for(caldav_ics, utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0), Some("u_abc123"));
    assert!(for_feishu.iter().find(|e| e.uid == "principal-id@example").unwrap().declined);
    assert!(!for_feishu.iter().find(|e| e.uid == "other-declined@example").unwrap().declined);

    let without_account = events_between(caldav_ics, utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0));
    assert!(!without_account.iter().find(|e| e.uid == "declined-me@example").unwrap().declined);
    assert!(without_account.iter().find(|e| e.uid == "uuid-email@example").unwrap().declined);

    let outlook_free = "\
BEGIN:VCALENDAR\n\
BEGIN:VEVENT\n\
UID:cdo-free@example\n\
SUMMARY:弹性办公备忘\n\
DTSTART:20261110T090000Z\n\
DTEND:20261110T100000Z\n\
X-MICROSOFT-CDO-BUSYSTATUS:FREE\n\
END:VEVENT\n\
END:VCALENDAR\n";
    let parsed = events_between(outlook_free, utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0));
    assert_eq!((parsed[0].free, parsed[0].declined), (true, false));
}

#[test]
fn multibyte_utf8_attendee_and_account_do_not_panic_when_stripping_mailto() {
    let ics = "\
BEGIN:VCALENDAR\n\
BEGIN:VEVENT\n\
UID:cn-attendee@example\n\
SUMMARY:中文参会人会议\n\
DTSTART:20261110T020000Z\n\
DTEND:20261110T030000Z\n\
ATTENDEE;PARTSTAT=DECLINED:张三的邮箱\n\
END:VEVENT\n\
END:VCALENDAR\n";
    let events = events_between_for(ics, utc(2026, 11, 10, 0, 0), utc(2026, 11, 11, 0, 0), Some("张三的邮箱"));
    assert_eq!(events.len(), 1);
    assert!(events[0].declined);
}

fn starts(text: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<i64> {
    events_between(text, from, to).iter().map(|event| event.start_ms).collect()
}

#[test]
fn outlook_zone_names_outside_the_common_ones_keep_their_own_time() {
    for (name, hour) in [("SE Asia Standard Time", 2), ("Arabian Standard Time", 5), ("Russian Standard Time", 6), ("E. Australia Standard Time", 23)] {
        let text = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID=\"{name}\":20261110T090000\nDURATION:PT30M\nEND:VEVENT\n");
        let day = if hour == 23 { 9 } else { 10 };
        assert_eq!(starts(&text, utc(2026, 11, 8, 0, 0), utc(2026, 11, 12, 0, 0)), [ms(2026, 11, day, hour, 0)], "{name}");
    }
}

#[test]
fn a_repeat_ends_on_the_last_day_of_its_own_zone() {
    let weekly = |zone: &str, start: &str, until: &str| {
        format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID={zone}:{start}\nDURATION:PT30M\nRRULE:FREQ=WEEKLY;UNTIL={until}\nEND:VEVENT\n")
    };
    let range = (utc(2026, 11, 28, 0, 0), utc(2026, 12, 20, 0, 0));
    let evening = weekly("Pacific/Honolulu", "20261109T210000", "20261130");
    assert_eq!(starts(&evening, range.0, range.1), [ms(2026, 12, 1, 7, 0)]);
    let floating = weekly("Pacific/Honolulu", "20261109T210000", "20261130T210000");
    assert_eq!(starts(&floating, range.0, range.1), [ms(2026, 12, 1, 7, 0)]);
    let early = weekly("Pacific/Kiritimati", "20261110T010000", "20261130");
    assert_eq!(starts(&early, range.0, range.1), Vec::<i64>::new());
    let exact = weekly("Pacific/Honolulu", "20261109T210000", "20261201T065959Z");
    assert_eq!(starts(&exact, range.0, range.1), Vec::<i64>::new());
}

#[test]
fn an_all_day_repeat_includes_its_last_day_in_every_zone() {
    let honolulu = zone(Some("Pacific/Honolulu"));
    let shanghai = zone(Some("Asia/Shanghai"));
    for tz in [honolulu, shanghai] {
        let day = |d: u32| tz.with_ymd_and_hms(2026, 11, d, 0, 0, 0).unwrap();
        for value in ["20261110", "20261110T000000Z", "20261110T235959Z", "20261110T235959"] {
            let until = Until::parse(value, tz, true).unwrap();
            assert!(until.allows(&day(10)) && !until.allows(&day(11)), "{value}");
        }
    }
    for (tz, value) in [(shanghai, "20261109T160000Z"), (shanghai, "20261110T155959Z"), (honolulu, "20261111T095959Z")] {
        let until = Until::parse(value, tz, true).unwrap();
        let allows = |d: u32| until.allows(&tz.with_ymd_and_hms(2026, 11, d, 0, 0, 0).unwrap());
        assert!(allows(10) && !allows(11), "{value}");
    }
}

#[test]
fn a_repeat_still_ends_when_its_last_moment_is_skipped_or_unreadable() {
    let daily = |until: &str| {
        format!("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART;TZID=America/New_York:20260306T023000\nDURATION:PT30M\nRRULE:FREQ=DAILY;UNTIL={until}\nEND:VEVENT\n")
    };
    let days = |until: &str| starts(&daily(until), utc(2026, 3, 1, 0, 0), utc(2026, 4, 1, 0, 0));
    let first_two = [ms(2026, 3, 6, 7, 30), ms(2026, 3, 7, 7, 30)];
    for until in ["20260308T023000", "20260307T073000z", "20260307t073000Z"] {
        let found = days(until);
        assert_eq!(found[..2], first_two, "{until}");
        assert!(found.iter().all(|at| *at <= ms(2026, 3, 8, 7, 30)), "{until}: {found:?}");
    }
    for until in ["", "soon", "20260230", "2026-03-07"] {
        assert_eq!(days(until), first_two[..1], "{until}");
    }
}

#[test]
fn one_broken_event_does_not_take_the_others_with_it() {
    let range = (utc(2026, 11, 9, 0, 0), utc(2026, 11, 12, 0, 0));
    let titles = |text: &str| events_between(text, range.0, range.1).into_iter().map(|event| event.title).collect::<Vec<_>>();
    let after = "BEGIN:VEVENT\nUID:b\nSUMMARY:after\nDTSTART:20261110T030000Z\nEND:VEVENT\n";
    let open_alarm = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\nBEGIN:VALARM\nTRIGGER:-PT5M\nEND:VEVENT\n{after}");
    assert_eq!(titles(&open_alarm), ["first", "after"]);
    let never_ended = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\n{after}");
    assert_eq!(titles(&never_ended), ["first", "after"]);
    for ending in ["", "END:VCALENDAR\n", "BEGIN:VALARM\nTRIGGER:-PT5M\nEND:VCALENDAR\n"] {
        let last = format!("BEGIN:VCALENDAR\n{after}BEGIN:VEVENT\nUID:c\nSUMMARY:last\nDTSTART:20261110T040000Z\n{ending}");
        assert_eq!(titles(&last), ["after", "last"], "{ending}");
    }
    for length in ["P99999999999999D", "P99999999999999999999999D", "PT9223372036854775807S"] {
        let huge = format!("BEGIN:VEVENT\nUID:a\nSUMMARY:first\nDTSTART:20261110T020000Z\nDURATION:{length}\nRRULE:FREQ=DAILY;COUNT=1\nEND:VEVENT\n{after}");
        assert_eq!(titles(&huge), ["first", "after"], "{length}");
    }
}

#[test]
fn events_without_a_uid_stay_apart() {
    let event = |title: &str, extra: &str| format!("BEGIN:VEVENT\nSUMMARY:{title}\nDTSTART:20261110T020000Z\nDURATION:PT30M\n{extra}END:VEVENT\n");
    let text = format!("{}{}", event("one", ""), event("two", "UID:\n"));
    let read = || events_between(&text, utc(2026, 11, 9, 0, 0), utc(2026, 11, 12, 0, 0)).into_iter().map(|event| event.uid).collect::<Vec<_>>();
    let uids = read();
    assert_eq!(uids.len(), 2);
    assert!(uids[0] != uids[1] && uids.iter().all(|uid| !uid.is_empty()));
    assert_eq!(uids, read());
}
