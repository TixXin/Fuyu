use chrono::{Local, TimeZone, Utc};
use fuyu_base::user_error::UserError;

use super::{
    caldav,
    fetch::{discovered_sub_calendars, events_from_feeds, fetch_ics, ungzip},
    snapshot::{window, window_for, CalendarEvents, CalendarSnapshot, CalendarSources, SourceProblem},
    sources::{CalendarSource, SourceKind, SubCalendar},
};

#[test]
fn gzip_bodies_are_unpacked_and_others_kept() {
    use std::io::Write;
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    packed.write_all(b"BEGIN:VCALENDAR").unwrap();
    assert_eq!(ungzip(&packed.finish().unwrap()).unwrap(), b"BEGIN:VCALENDAR");
    assert_eq!(ungzip(b"BEGIN:VCALENDAR").unwrap(), b"BEGIN:VCALENDAR");
    assert!(ungzip(&[0x1f, 0x8b, 0, 0]).is_err());
}

#[test]
fn a_failed_subscription_never_shows_the_link() {
    let link = "webcal://127.0.0.1:1/calendar/ical/private-s3cr3t-token/basic.ics";
    let error = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(fetch_ics(link)).unwrap_err();
    assert_eq!(error.code(), "calendar.unreachable");
    let shown = serde_json::to_string(&error).unwrap() + &error.to_string();
    assert!(!shown.contains("s3cr3t") && !shown.contains("/calendar/ical"), "{shown}");
}

#[test]
fn a_link_echoed_back_is_hidden() {
    let link = "https://example.com/private-s3cr3t/basic.ics";
    let error = UserError::new("calendar.read", "Could not read.").detail(format!("for url ({link})")).redact(link);
    assert!(!serde_json::to_string(&error).unwrap().contains("s3cr3t"));
}

#[test]
fn the_host_reads_each_problem_as_its_reason_and_message() {
    let snapshot = CalendarSnapshot {
        problems: vec![SourceProblem { source_id: "cal-1".into(), message: UserError::new("calendar.linkExpired", "The link has expired.") }],
        fetched_at: 5,
        source_count: 1,
        ..CalendarSnapshot::default()
    };
    let events = serde_json::to_value(CalendarEvents::from(snapshot)).unwrap();
    assert_eq!(events["problems"], serde_json::json!([{ "sourceId": "cal-1", "reason": "calendar.linkExpired", "message": "The link has expired." }]));
    assert_eq!((events["fetchedAt"].as_i64(), events["sourceCount"].as_u64()), (Some(5), Some(1)));
}

#[test]
fn the_host_sees_each_calendar_without_its_account_or_address() {
    let saved = CalendarSource {
        id: "cal-1".into(),
        kind: SourceKind::Caldav,
        name: "Work".into(),
        url: "https://dav.example/me/".into(),
        host: "dav.example".into(),
        username: "me@example.com".into(),
        calendars: Vec::new(),
    };
    let shown = serde_json::to_value(CalendarSources::from(vec![saved])).unwrap();
    assert_eq!(shown, serde_json::json!({ "sources": [{ "id": "cal-1", "kind": "caldav", "name": "Work", "host": "dav.example" }] }));
}

#[test]
fn the_window_runs_from_last_month_to_next_month() {
    let local = |y, m, d| Local.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap().with_timezone(&Utc);
    let (from, to) = window(Local.with_ymd_and_hms(2026, 11, 7, 15, 30, 0).unwrap());
    assert_eq!((from, to), (local(2026, 10, 1), local(2027, 1, 1)));
    let (from, to) = window(Local.with_ymd_and_hms(2027, 1, 31, 23, 0, 0).unwrap());
    assert_eq!((from, to), (local(2026, 12, 1), local(2027, 3, 1)));
}

#[test]
fn the_holiday_calendar_keeps_this_year_and_next() {
    let local = |y, m, d| Local.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap().with_timezone(&Utc);
    let source = |kind, host: &str| CalendarSource { id: "h".into(), kind, name: "节假日".into(), url: String::new(), host: host.into(), username: String::new(), calendars: Vec::new() };
    let now = Local.with_ymd_and_hms(2026, 11, 19, 9, 0, 0).unwrap();
    assert_eq!(window_for(&source(SourceKind::Ics, "calendars.icloud.com"), now), (local(2026, 1, 1), local(2028, 1, 1)));
    assert_eq!(window_for(&source(SourceKind::Ics, "calendar.google.com"), now), (local(2026, 10, 1), local(2027, 1, 1)));
    let january = Local.with_ymd_and_hms(2027, 1, 5, 9, 0, 0).unwrap();
    assert_eq!(window_for(&source(SourceKind::Ics, "calendars.icloud.com"), january), (local(2026, 12, 1), local(2029, 1, 1)));
}

#[test]
fn sub_calendar_names_are_preserved_with_fallback_to_source_name() {
    let source = CalendarSource {
        id: "cal-1".into(),
        kind: SourceKind::Caldav,
        name: "飞书".into(),
        url: "https://caldav.feishu.cn".into(),
        host: "caldav.feishu.cn".into(),
        username: "alice@example.com".into(),
        calendars: Vec::new(),
    };
    let ics_of = |uid: &str, extra: &str| {
        format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{uid}\nSUMMARY:{uid}\nDTSTART:20261110T020000Z\nDTEND:20261110T030000Z\n{extra}END:VEVENT\nEND:VCALENDAR\n")
    };
    let feeds = [
        caldav::CalendarFeed {
            displayname: Some("个人日历".into()),
            color: Some("#3b82f6".into()),
            texts: vec![ics_of("e1", "ATTENDEE;PARTSTAT=DECLINED:mailto:alice@example.com\n")],
        },
        caldav::CalendarFeed { displayname: Some("公共会议室".into()), color: Some("#10b981".into()), texts: vec![ics_of("e2", "TRANSP:TRANSPARENT\n")] },
        caldav::CalendarFeed { displayname: None, color: None, texts: vec![ics_of("e3", "")] },
    ];
    let from = Utc.with_ymd_and_hms(2026, 11, 10, 0, 0, 0).unwrap();
    let to = Utc.with_ymd_and_hms(2026, 11, 11, 0, 0, 0).unwrap();
    let parsed = events_from_feeds(&source, &feeds, from, to);
    let summary: Vec<(&str, &str, bool, bool)> = parsed.iter().map(|e| (e.uid.as_str(), e.calendar.as_str(), e.declined, e.free)).collect();
    assert_eq!(summary, [("e1", "个人日历", true, false), ("e2", "公共会议室", false, true), ("e3", "飞书", false, false)]);
    let subs = discovered_sub_calendars(&source, &feeds);
    assert_eq!(
        subs,
        [
            SubCalendar { name: "个人日历".into(), color: Some("#3b82f6".into()) },
            SubCalendar { name: "公共会议室".into(), color: Some("#10b981".into()) },
            SubCalendar { name: "飞书".into(), color: None },
        ]
    );
}
