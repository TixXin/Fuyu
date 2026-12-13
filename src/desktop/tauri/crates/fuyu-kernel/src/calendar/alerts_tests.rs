use std::collections::{BTreeMap, HashSet};

use chrono::{Local, TimeZone};

use super::{
    alerts::{
        due_meeting_banner, evaluate_health_notices, format_health_reminder, format_holiday_eve_reminder,
        format_meeting_reminder, holiday_eve, holiday_title_name, meeting_banner_id, next_wakeup_ms,
        opens_on_body_click, reminder_action_label, resolve_candidates, resolve_join_target, upcoming_meeting, EVE_HOUR,
        HEALTH_REMINDER_PREFIX, STARTED_HOLD_MS,
    },
    ics::CalendarEvent,
    prefs::{
        extract_custom_meeting_link, merge_duplicate_events, normalize_remind_minutes, parse_meeting_domain,
        todo_events, CalendarPrefs, CountdownScope, PreparedEvent, TodoInput,
    },
};
use crate::{
    integration_health::{IntegrationHealth, IntegrationHealthStatus},
    locale::Locale,
    reminders::ReminderIcon,
};

const MIN: i64 = 60_000;
const DAY: i64 = 86_400_000;

fn day_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Local.with_ymd_and_hms(year, month, day, hour, minute, 0).single().unwrap().timestamp_millis()
}

fn make_event(uid: &str, title: &str, start_ms: i64, end_ms: i64) -> CalendarEvent {
    CalendarEvent {
        uid: uid.to_owned(),
        title: title.to_owned(),
        start_ms,
        end_ms,
        all_day: false,
        location: None,
        meeting_link: None,
        calendar: "飞书".to_owned(),
        declined: false,
        free: false,
    }
}

fn all_day(title: &str, year: i32, month: u32, day: u32, days: i64) -> CalendarEvent {
    let start_ms = day_ms(year, month, day, 0, 0);
    CalendarEvent {
        uid: title.to_owned(),
        title: title.to_owned(),
        start_ms,
        end_ms: start_ms + days * DAY,
        all_day: true,
        location: None,
        meeting_link: None,
        calendar: "中国节假日".to_owned(),
        declined: false,
        free: false,
    }
}

#[test]
fn duplicate_events_merge_by_title_time_all_day_and_location() {
    let start = day_ms(2026, 12, 7, 10, 0);
    let end = day_ms(2026, 12, 7, 11, 0);
    let mut feishu = make_event("f1", "产品周会", start, end);
    feishu.location = Some("3 楼大会议室".into());
    feishu.free = true;

    let mut outlook = make_event("o1", "  产品周会 ", start, end);
    outlook.location = Some("3 楼大会议室 ".into());
    outlook.meeting_link = Some("https://vc.feishu.cn/j/123".into());
    outlook.calendar = "Outlook".into();

    let mut diff_time = make_event("o2", "产品周会", start + 60 * MIN, end + 60 * MIN);
    diff_time.location = Some("3 楼大会议室".into());
    diff_time.calendar = "Outlook".into();

    let mut diff_loc = make_event("o3", "产品周会", start, end);
    diff_loc.location = Some("5 楼会议室".into());
    diff_loc.calendar = "Google".into();

    let mut no_loc = make_event("o4", "产品周会", start, end);
    no_loc.calendar = "iCloud".into();

    let mut all_day_same = make_event("o5", "产品周会", start, end);
    all_day_same.all_day = true;
    all_day_same.location = Some("3 楼大会议室".into());
    all_day_same.calendar = "Outlook".into();

    let raw = vec![feishu, outlook, diff_time, diff_loc, no_loc, all_day_same]
        .into_iter()
        .map(PreparedEvent::from_event)
        .collect();
    let merged = merge_duplicate_events(raw);
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0].event.uid, "f1");
    assert_eq!(merged[0].event.calendar, "飞书");
    assert_eq!(merged[0].calendars, vec!["飞书", "Outlook", "iCloud"]);
    assert_eq!(merged[0].event.location.as_deref(), Some("3 楼大会议室"));
    assert_eq!(merged[0].event.meeting_link.as_deref(), Some("https://vc.feishu.cn/j/123"));
    assert!(!merged[0].event.free);

    let mut r1 = make_event("r1", "双端同步", start, end);
    r1.calendar = "Outlook".into();
    let mut r2 = make_event("r2", "双端同步", start, end);
    r2.location = Some("Room A".into());
    r2.calendar = "飞书".into();
    let rev = merge_duplicate_events(vec![PreparedEvent::from_event(r1), PreparedEvent::from_event(r2)]);
    assert_eq!(rev.len(), 1);
    assert_eq!(rev[0].event.location.as_deref(), Some("Room A"));
    assert_eq!(rev[0].calendars, vec!["Outlook", "飞书"]);

    let again = merge_duplicate_events(merged.clone());
    assert_eq!(again, merged);
}

#[test]
fn merge_skips_todo_and_untitled_events() {
    let start = day_ms(2026, 12, 7, 14, 0);
    let end = day_ms(2026, 12, 7, 14, 30);
    let mut a1 = make_event("a1", "1:1 Sync", start, end);
    a1.calendar = "Feishu".into();
    let mut a2 = make_event("a2", "1:1  sync", start, end);
    a2.calendar = "Outlook".into();
    let mut todo = make_event("todo:1", "1:1 Sync", start, end);
    todo.calendar = "待办".into();
    let mut u1 = make_event("u1", "   ", start, end);
    u1.calendar = "Feishu".into();
    let mut u2 = make_event("u2", "", start, end);
    u2.calendar = "Outlook".into();

    let merged = merge_duplicate_events(vec![a1, a2, todo, u1, u2].into_iter().map(PreparedEvent::from_event).collect());
    assert_eq!(merged.len(), 4);
    assert_eq!(merged[0].calendars, vec!["Feishu", "Outlook"]);
    assert_eq!(merged[1].event.uid, "todo:1");
    assert_eq!(merged[2].event.uid, "u1");
    assert_eq!(merged[3].event.uid, "u2");
}

#[test]
fn prefs_and_custom_domain_matching_match_typescript() {
    assert_eq!(normalize_remind_minutes(60), 60);
    assert_eq!(normalize_remind_minutes(7), 10);

    let bad = CalendarPrefs {
        hold_minutes: 99,
        banner_minutes: 7,
        custom_meeting_domain: "  vc.corp.example.com\n ".into(),
        ..CalendarPrefs::default()
    }
    .normalized();
    assert_eq!(bad.hold_minutes, 5);
    assert_eq!(bad.banner_minutes, 1);
    assert_eq!(bad.custom_meeting_domain, "vc.corp.example.com");

    assert_eq!(parse_meeting_domain("vc.corp.example.com").as_deref(), Some("vc.corp.example.com"));
    assert_eq!(parse_meeting_domain("  HTTPS://Room.Corp.Example.com/j/42?pw=1 ").as_deref(), Some("room.corp.example.com"));
    assert_eq!(parse_meeting_domain("vc.corp.example.com:8443").as_deref(), Some("vc.corp.example.com:8443"));
    assert_eq!(parse_meeting_domain(""), None);
    assert_eq!(parse_meeting_domain("localhost"), None);
    assert_eq!(parse_meeting_domain("ftp://vc.corp.example.com"), None);
    assert_eq!(parse_meeting_domain("vc.corp.example.com:99999"), None);
    assert_eq!(parse_meeting_domain("bad domain.com"), None);

    assert_eq!(
        extract_custom_meeting_link("3F 会议室 https://vc.corp.example.com/r/987654。", "corp.example.com").as_deref(),
        Some("https://vc.corp.example.com/r/987654")
    );
    assert_eq!(extract_custom_meeting_link("http://vc.corp.example.com/r/1", "vc.corp.example.com"), None);
    assert_eq!(extract_custom_meeting_link("https://evil-example.com/r/1", "example.com"), None);

    let mut internal = make_event("e1", "内部评审", 100 * MIN, 130 * MIN);
    internal.location = Some("线上 https://vc.corp.example.com/m/11".into());
    let mut declined = make_event("e2", "已拒绝周会", 100 * MIN, 130 * MIN);
    declined.declined = true;
    let mut has_link = make_event("e3", "已有链接", 100 * MIN, 130 * MIN);
    has_link.location = Some("https://vc.corp.example.com/m/22".into());
    has_link.meeting_link = Some("https://vc.feishu.cn/j/99".into());

    let prefs = CalendarPrefs { custom_meeting_domain: "vc.corp.example.com".into(), ..CalendarPrefs::default() };
    let prepared = resolve_candidates(&[internal, declined, has_link], &prefs);
    assert_eq!(prepared.len(), 2);
    assert_eq!(prepared[0].event.meeting_link.as_deref(), Some("https://vc.corp.example.com/m/11"));
    assert_eq!(prepared[1].event.meeting_link.as_deref(), Some("https://vc.feishu.cn/j/99"));
}

#[test]
fn upcoming_and_banner_dedup_hold_and_join_shortcut_match_typescript() {
    let now = day_ms(2026, 12, 7, 9, 55);
    let start = day_ms(2026, 12, 7, 10, 0);
    let end = day_ms(2026, 12, 7, 10, 30);

    let feishu = make_event("f1", "双端会议", start, end);
    let mut outlook = make_event("o1", "双端会议", start, end);
    outlook.calendar = "Outlook".into();
    outlook.meeting_link = Some("https://vc.feishu.cn/j/999".into());
    let mut birthday = make_event("b1", "生日派对", start - 2 * MIN, end);
    birthday.calendar = "生日".into();
    birthday.meeting_link = Some("https://meet.google.com/aaa-bbbb-ccc".into());

    let raw = vec![feishu, outlook, birthday];
    let prefs = CalendarPrefs {
        hidden_calendars: vec!["生日".into()],
        no_countdown_calendars: vec!["Outlook".into()],
        countdown_scope: CountdownScope::MeetingsOnly,
        banner_enabled: true,
        banner_minutes: 5,
        merge_duplicate_events: true,
        pause_media_on_join: true,
        ..CalendarPrefs::default()
    };

    let upcoming = upcoming_meeting(&raw, now, 10, &prefs).unwrap();
    assert_eq!(upcoming.event.title, "双端会议");
    assert_eq!(upcoming.event.meeting_link.as_deref(), Some("https://vc.feishu.cn/j/999"));
    assert_eq!(upcoming.calendars, vec!["飞书", "Outlook"]);

    let target = resolve_join_target(true, &raw, now, 10, &prefs).unwrap();
    assert_eq!(target.link, "https://vc.feishu.cn/j/999");
    assert!(target.pause_media);
    assert_eq!(resolve_join_target(false, &raw, now, 10, &prefs), None);

    let mut reminded = HashSet::new();
    let first = due_meeting_banner(&raw, now, &prefs, &reminded).unwrap();
    assert_eq!(first.id, meeting_banner_id("f1", start));
    assert_eq!(first.minutes, 5);

    let masked = format_meeting_reminder(&first, false, Locale::Chinese);
    assert_eq!(masked.title, "会议");
    assert_eq!(masked.detail.as_deref(), Some("5 分钟后"));
    assert!(masked.completable);
    assert_eq!(reminder_action_label(&masked.id, Locale::Chinese), Some("立即加入"));

    let visible = format_meeting_reminder(&first, true, Locale::English);
    assert_eq!(visible.title, "双端会议");
    assert_eq!(visible.detail.as_deref(), Some("in 5 min"));
    assert_eq!(reminder_action_label(&visible.id, Locale::English), Some("Join now"));

    reminded.insert(first.id);
    assert_eq!(due_meeting_banner(&raw, now + MIN, &prefs, &reminded), None);

    let mut all_blocked = prefs.clone();
    all_blocked.no_countdown_calendars = vec!["飞书".into(), "Outlook".into()];
    assert_eq!(upcoming_meeting(&raw, now, 10, &all_blocked), None);
    assert_eq!(due_meeting_banner(&raw, now, &all_blocked, &HashSet::new()), None);
}

#[test]
fn hold_minutes_and_started_hold_match_typescript() {
    let start = 1_000 * MIN;
    let end = start + 30 * MIN;
    let review = make_event("r", "架构评审", start, end);
    let default_prefs = CalendarPrefs::default();

    assert_eq!(upcoming_meeting(std::slice::from_ref(&review), start + 2 * MIN, 10, &default_prefs).unwrap().minutes, 0);
    assert_eq!(upcoming_meeting(std::slice::from_ref(&review), start + STARTED_HOLD_MS, 10, &default_prefs), None);

    let zero_hold = CalendarPrefs { hold_minutes: 0, ..CalendarPrefs::default() };
    assert_eq!(upcoming_meeting(std::slice::from_ref(&review), start, 10, &zero_hold), None);

    let until_end = CalendarPrefs { hold_minutes: -1, ..CalendarPrefs::default() };
    let mid = start + 8 * MIN + 20_000;
    let showing = upcoming_meeting(std::slice::from_ref(&review), mid, 10, &until_end).unwrap();
    assert_eq!(showing.minutes, 0);
    assert_eq!(showing.remaining_end_minutes, Some(22));
    assert_eq!(upcoming_meeting(&[review], end, 10, &until_end), None);
}

#[test]
fn holiday_eve_triggers_once_for_makeup_workday_and_break_start() {
    let events = vec![
        all_day("中秋节（休）", 2026, 9, 25, 3),
        all_day("国庆节（休）", 2026, 10, 1, 7),
        all_day("补班（班）", 2026, 9, 20, 1),
        all_day("补班（班）", 2026, 10, 10, 1),
        all_day("中秋节", 2026, 9, 25, 1),
    ];
    let at = |y, m, d, h| Local.with_ymd_and_hms(y, m, d, h, 30, 0).single().unwrap();

    assert_eq!(holiday_title_name("国庆节（休）"), "国庆节");
    assert_eq!(holiday_title_name("春节 (休)"), "春节");
    assert_eq!(holiday_title_name("补班（班）"), "补班");

    let work_eve = holiday_eve(&events, at(2026, 9, 19, 20), EVE_HOUR).unwrap();
    assert_eq!(holiday_eve(&events, at(2026, 9, 19, 19), EVE_HOUR), None);
    let work_reminder = format_holiday_eve_reminder(&work_eve, Locale::Chinese);
    assert_eq!(work_reminder.id, "calendar.eve.2026-09-20");
    assert_eq!(work_reminder.icon, ReminderIcon::Bell);
    assert_eq!(work_reminder.title, "明天调休，要上班");
    assert_eq!(work_reminder.detail.as_deref(), Some("9月20日 周日"));
    assert!(!work_reminder.snoozable);

    let mid_autumn = holiday_eve(&events, at(2026, 9, 24, 21), EVE_HOUR).unwrap();
    let off_zh = format_holiday_eve_reminder(&mid_autumn, Locale::Chinese);
    assert_eq!(off_zh.id, "calendar.eve.2026-09-25");
    assert_eq!(off_zh.icon, ReminderIcon::Coffee);
    assert_eq!(off_zh.title, "明天起中秋节放假");
    assert_eq!(off_zh.detail.as_deref(), Some("共 3 天"));

    let off_en = format_holiday_eve_reminder(&mid_autumn, Locale::English);
    assert_eq!(off_en.title, "中秋节 break starts tomorrow");
    assert_eq!(off_en.detail.as_deref(), Some("3 days off"));

    assert!(holiday_eve(&events, at(2026, 9, 30, 21), EVE_HOUR).is_some());
    assert!(holiday_eve(&events, at(2026, 10, 9, 22), EVE_HOUR).is_some());
    assert_eq!(holiday_eve(&events, at(2026, 9, 25, 21), EVE_HOUR), None);
    assert_eq!(holiday_eve(&events, at(2026, 11, 20, 21), EVE_HOUR), None);

    let qingming = vec![all_day("清明节（休）", 2027, 4, 5, 1)];
    let weekend_start = holiday_eve(&qingming, at(2027, 4, 2, 20), EVE_HOUR).unwrap();
    let qingming_reminder = format_holiday_eve_reminder(&weekend_start, Locale::Chinese);
    assert_eq!(qingming_reminder.id, "calendar.eve.2027-04-03");
    assert_eq!(qingming_reminder.title, "明天起清明节放假");
    assert_eq!(qingming_reminder.detail.as_deref(), Some("共 3 天"));
}

#[test]
fn timed_todos_become_calendar_events_with_links() {
    let now = day_ms(2026, 11, 7, 9, 0);
    let todos = [
        TodoInput { id: "1", title: "15:00 周会", completed: false },
        TodoInput { id: "2", title: "9:30-10:15 站会 https://meeting.tencent.com/dm/abc", completed: false },
        TodoInput { id: "3", title: "14：00～15：30 评审", completed: false },
        TodoInput { id: "4", title: "写周报", completed: false },
        TodoInput { id: "5", title: "16:00 已完成", completed: true },
        TodoInput { id: "6", title: "25:00 不对", completed: false },
        TodoInput { id: "7", title: "15:00", completed: false },
    ];
    let events = todo_events(&todos, now, "任务清单");
    assert_eq!(events.len(), 3);
    assert_eq!((events[0].title.as_str(), events[0].start_ms, events[0].end_ms, events[0].meeting_link.as_deref()), ("周会", day_ms(2026, 11, 7, 15, 0), day_ms(2026, 11, 7, 15, 30), None));
    assert_eq!((events[1].title.as_str(), events[1].start_ms, events[1].end_ms, events[1].meeting_link.as_deref()), ("站会", day_ms(2026, 11, 7, 9, 30), day_ms(2026, 11, 7, 10, 15), Some("https://meeting.tencent.com/dm/abc")));
    assert_eq!((events[2].title.as_str(), events[2].start_ms, events[2].end_ms, events[2].meeting_link.as_deref()), ("评审", day_ms(2026, 11, 7, 14, 0), day_ms(2026, 11, 7, 15, 30), None));
}

#[test]
fn health_notices_fire_at_threshold_dedup_by_signature_and_clear_on_recovery() {
    let failing = IntegrationHealth {
        status: IntegrationHealthStatus::AuthFailed,
        last_success_at: Some(100),
        first_failure_at: Some(1_000),
        consecutive_failures: 3,
        error_code: Some("calendar.linkExpired".into()),
    };
    let entry = super::alerts::HealthNoticeInput {
        source_id: "cal-1".into(),
        label: "工作日历".into(),
        health: failing.clone(),
    };
    let dismissed = BTreeMap::new();
    let first = evaluate_health_notices(std::slice::from_ref(&entry), 2_000, &dismissed);
    assert_eq!(first.to_notify.len(), 1);
    assert!(first.changed);

    let reminder = format_health_reminder(&first.to_notify[0], Locale::Chinese);
    assert_eq!(reminder.id, format!("{HEALTH_REMINDER_PREFIX}cal-1"));
    assert_eq!(reminder.source, "calendar.health");
    assert_eq!(reminder.icon, ReminderIcon::Flag);
    assert_eq!(reminder.title, "工作日历 同步持续异常");
    assert!(reminder.completable);
    assert_eq!(reminder_action_label(&reminder.id, Locale::Chinese), Some("前往设置"));
    assert_eq!(reminder_action_label(&reminder.id, Locale::English), Some("Open settings"));
    assert!(opens_on_body_click(&reminder.id));

    let second = evaluate_health_notices(std::slice::from_ref(&entry), 3_000, &first.next_dismissed);
    assert!(second.to_notify.is_empty());
    assert!(!second.changed);

    let recovered = super::alerts::HealthNoticeInput {
        source_id: "cal-1".into(),
        label: "工作日历".into(),
        health: IntegrationHealth::default(),
    };
    let third = evaluate_health_notices(&[recovered], 4_000, &first.next_dismissed);
    assert!(third.to_notify.is_empty());
    assert!(third.changed);
    assert!(third.next_dismissed.is_empty());
}

#[test]
fn next_wakeup_targets_meeting_lead_time_or_refresh() {
    let local_now = Local.with_ymd_and_hms(2026, 12, 7, 9, 55, 0).single().unwrap();
    let now = local_now.timestamp_millis();
    let meeting = make_event("m1", "站会", now + 2 * MIN, now + 32 * MIN);
    let prefs = CalendarPrefs { banner_enabled: true, banner_minutes: 1, ..CalendarPrefs::default() };
    assert_eq!(next_wakeup_ms(&[meeting], now, &prefs, Some(now + 15 * MIN), local_now), now + MIN);
}
