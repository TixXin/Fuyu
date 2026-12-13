use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike, Weekday};

use super::{
    ics::CalendarEvent,
    prefs::{merge_duplicate_events, CalendarPrefs, CountdownScope, PreparedEvent},
};
use crate::{
    integration_health::{IntegrationHealth, IntegrationHealthStatus},
    kernel::{
        reminders::{Reminder, ReminderIcon},
        Locale,
    },
};

pub(crate) const STARTED_HOLD_MS: i64 = 5 * 60_000;
pub(crate) const EVE_HOUR: u32 = 20;
pub(crate) const FAILURE_COUNT_THRESHOLD: u32 = 3;
pub(crate) const FAILURE_DURATION_MS: i64 = 30 * 60_000;
pub(crate) const HEALTH_REMINDER_PREFIX: &str = "calendar.health.";
pub(crate) const MEETING_REMINDER_PREFIX: &str = "calendar-meeting:";
const MAX_BREAK_DAYS: i64 = 31;
const DAY_MS: f64 = 86_400_000.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpcomingMeeting {
    pub(crate) event: CalendarEvent,
    pub(crate) calendars: Vec<String>,
    pub(crate) minutes: i64,
    pub(crate) remaining_end_minutes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JoinTarget {
    pub(crate) link: String,
    pub(crate) pause_media: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DueMeetingBanner {
    pub(crate) id: String,
    pub(crate) event: CalendarEvent,
    pub(crate) minutes: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HolidayMark {
    Off,
    Work,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HolidayEve {
    Work { date: String },
    Off { date: String, name: Option<String>, length: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HealthNoticeInput {
    pub(crate) source_id: String,
    pub(crate) label: String,
    pub(crate) health: IntegrationHealth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HealthNoticeCandidate {
    pub(crate) source_id: String,
    pub(crate) label: String,
    pub(crate) health: IntegrationHealth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HealthNoticeEvaluation {
    pub(crate) to_notify: Vec<HealthNoticeCandidate>,
    pub(crate) next_dismissed: BTreeMap<String, String>,
    pub(crate) changed: bool,
}

pub(crate) fn hold_end_ms(start_ms: i64, end_ms: i64, hold_minutes: i32) -> i64 {
    if hold_minutes == 0 {
        return start_ms;
    }
    if hold_minutes == -1 {
        return end_ms;
    }
    end_ms.min(start_ms + i64::from(hold_minutes) * 60_000)
}

fn is_calendar_excluded(
    event: &PreparedEvent,
    hidden: Option<&HashSet<&str>>,
    no_countdown: Option<&HashSet<&str>>,
) -> bool {
    let sources = event.sources();
    if sources.is_empty() {
        return false;
    }
    if hidden.is_none() && no_countdown.is_none() {
        return false;
    }
    sources.iter().all(|key| {
        hidden.is_some_and(|set| set.contains(key.as_str()))
            || no_countdown.is_some_and(|set| set.contains(key.as_str()))
    })
}

pub(super) fn resolve_candidates(events: &[CalendarEvent], prefs: &CalendarPrefs) -> Vec<PreparedEvent> {
    let hidden_set: HashSet<&str> = prefs
        .hidden_calendars
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    let blocked_set: HashSet<&str> = prefs
        .no_countdown_calendars
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    let hidden = (!hidden_set.is_empty()).then_some(&hidden_set);
    let blocked = (!blocked_set.is_empty()).then_some(&blocked_set);
    let mut filtered = Vec::new();
    for raw in events {
        if raw.all_day || raw.end_ms <= raw.start_ms {
            continue;
        }
        if prefs.hide_declined && raw.declined {
            continue;
        }
        let prepared = PreparedEvent::from_event(raw.clone());
        if is_calendar_excluded(&prepared, hidden, None) {
            continue;
        }
        filtered.push(prepared.with_custom_domain(&prefs.custom_meeting_domain));
    }
    let merged = if prefs.merge_duplicate_events {
        merge_duplicate_events(filtered)
    } else {
        filtered
    };
    merged
        .into_iter()
        .filter(|item| {
            if prefs.ignore_free_in_countdown && item.event.free {
                return false;
            }
            if is_calendar_excluded(item, hidden, blocked) {
                return false;
            }
            true
        })
        .collect()
}

fn ceil_minutes(diff_ms: i64) -> i64 {
    if diff_ms <= 0 {
        1
    } else {
        ((diff_ms - 1) / 60_000 + 1).max(1)
    }
}

pub(crate) fn upcoming_meeting(
    events: &[CalendarEvent],
    now_ms: i64,
    remind_minutes: u32,
    prefs: &CalendarPrefs,
) -> Option<UpcomingMeeting> {
    if remind_minutes == 0 {
        return None;
    }
    let window = i64::from(remind_minutes) * 60_000;
    let mut candidates = Vec::new();
    for item in resolve_candidates(events, prefs) {
        if prefs.countdown_scope == CountdownScope::MeetingsOnly && item.event.meeting_link.is_none() {
            continue;
        }
        if item.event.start_ms - now_ms <= window
            && now_ms < hold_end_ms(item.event.start_ms, item.event.end_ms, prefs.hold_minutes)
        {
            candidates.push(item);
        }
    }
    let future = candidates.iter().filter(|item| item.event.start_ms > now_ms).min_by_key(|item| item.event.start_ms).cloned();
    let soonest = future.or_else(|| candidates.into_iter().max_by_key(|item| item.event.start_ms))?;
    if soonest.event.start_ms > now_ms {
        let minutes = ceil_minutes(soonest.event.start_ms - now_ms);
        return Some(UpcomingMeeting {
            event: soonest.event,
            calendars: soonest.calendars,
            minutes,
            remaining_end_minutes: None,
        });
    }
    let remaining_end_minutes = (prefs.hold_minutes == -1).then(|| ceil_minutes(soonest.event.end_ms - now_ms));
    Some(UpcomingMeeting {
        event: soonest.event,
        calendars: soonest.calendars,
        minutes: 0,
        remaining_end_minutes,
    })
}

pub(crate) fn resolve_join_target(
    enabled: bool,
    events: &[CalendarEvent],
    now_ms: i64,
    remind_minutes: u32,
    prefs: &CalendarPrefs,
) -> Option<JoinTarget> {
    if !enabled {
        return None;
    }
    let upcoming = upcoming_meeting(events, now_ms, remind_minutes, prefs)?;
    let link = upcoming.event.meeting_link.as_deref()?.trim();
    if link.is_empty() {
        return None;
    }
    Some(JoinTarget { link: link.to_owned(), pause_media: prefs.pause_media_on_join })
}

pub(crate) fn meeting_banner_id(uid: &str, start_ms: i64) -> String {
    format!("{MEETING_REMINDER_PREFIX}{uid}:{start_ms}")
}

pub(crate) fn due_meeting_banner(
    events: &[CalendarEvent],
    now_ms: i64,
    prefs: &CalendarPrefs,
    reminded: &HashSet<String>,
) -> Option<DueMeetingBanner> {
    if !prefs.banner_enabled {
        return None;
    }
    let lead = i64::from(prefs.banner_minutes) * 60_000;
    let mut due = Vec::new();
    for item in resolve_candidates(events, prefs) {
        let id = meeting_banner_id(&item.event.uid, item.event.start_ms);
        if reminded.contains(&id) {
            continue;
        }
        let latest = item.event.end_ms.min(item.event.start_ms + STARTED_HOLD_MS);
        if now_ms >= item.event.start_ms - lead && now_ms < latest {
            due.push(item.event);
        }
    }
    due.sort_by_key(|event| event.start_ms);
    let first = due.into_iter().next()?;
    let minutes = if first.start_ms > now_ms { ceil_minutes(first.start_ms - now_ms) } else { 0 };
    Some(DueMeetingBanner { id: meeting_banner_id(&first.uid, first.start_ms), event: first, minutes })
}

pub(crate) fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    if id.starts_with(MEETING_REMINDER_PREFIX) {
        return Some(match locale {
            Locale::Chinese => "立即加入",
            Locale::English => "Join now",
        });
    }
    if id.starts_with(HEALTH_REMINDER_PREFIX) {
        return Some(match locale {
            Locale::Chinese => "前往设置",
            Locale::English => "Open settings",
        });
    }
    None
}

pub(crate) fn opens_on_body_click(id: &str) -> bool {
    id.starts_with(HEALTH_REMINDER_PREFIX)
}

pub(crate) fn format_meeting_reminder(due: &DueMeetingBanner, show_title: bool, locale: Locale) -> Reminder {
    let title = if show_title && !due.event.title.is_empty() {
        due.event.title.clone()
    } else {
        match locale {
            Locale::Chinese => "会议".to_owned(),
            Locale::English => "Meeting".to_owned(),
        }
    };
    let detail = match locale {
        Locale::Chinese => {
            if due.minutes > 0 {
                format!("{} 分钟后", due.minutes)
            } else {
                "已开始".to_owned()
            }
        }
        Locale::English => {
            if due.minutes == 1 {
                "in 1 min".to_owned()
            } else if due.minutes > 1 {
                format!("in {} min", due.minutes)
            } else {
                "started".to_owned()
            }
        }
    };
    let has_link = due.event.meeting_link.as_deref().is_some_and(|link| !link.trim().is_empty());
    Reminder {
        id: due.id.clone(),
        source: "calendar".to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail),
        snoozable: true,
        completable: has_link,
        owner_snoozes: false,
    }
}

fn strip_holiday_mark_suffix(title: &str, marker: char) -> Option<&str> {
    let trimmed = title.trim();
    let without_close = trimmed.strip_suffix('）').or_else(|| trimmed.strip_suffix(')'))?;
    let without_mark = without_close.strip_suffix(marker)?;
    without_mark.strip_suffix('（').or_else(|| without_mark.strip_suffix('('))
}

pub(crate) fn parse_holiday_title_mark(title: &str) -> Option<HolidayMark> {
    if strip_holiday_mark_suffix(title, '班').is_some() {
        return Some(HolidayMark::Work);
    }
    if strip_holiday_mark_suffix(title, '休').is_some() {
        return Some(HolidayMark::Off);
    }
    None
}

pub(crate) fn holiday_title_name(title: &str) -> String {
    let mut current = title.trim();
    if let Some(rest) = strip_holiday_mark_suffix(current, '休') {
        current = rest;
    }
    if let Some(rest) = strip_holiday_mark_suffix(current, '班') {
        current = rest;
    }
    current.trim().to_owned()
}

pub(crate) fn build_holiday_mark_map(events: &[CalendarEvent]) -> HashMap<NaiveDate, HolidayMark> {
    let mut map = HashMap::new();
    for event in events {
        if !event.all_day {
            continue;
        }
        let Some(mark) = parse_holiday_title_mark(&event.title) else { continue };
        let Some(start) = Local.timestamp_millis_opt(event.start_ms).single() else { continue };
        let first_date = start.date_naive();
        let span = (((event.end_ms - event.start_ms) as f64) / DAY_MS).round().clamp(1.0, MAX_BREAK_DAYS as f64) as i64;
        for offset in 0..span {
            let date = first_date + Duration::days(offset);
            if mark == HolidayMark::Work || !map.contains_key(&date) {
                map.insert(date, mark);
            }
        }
    }
    map
}

pub(crate) fn is_statutory_workday(date: NaiveDate, marks: &HashMap<NaiveDate, HolidayMark>) -> bool {
    match marks.get(&date) {
        Some(HolidayMark::Work) => true,
        Some(HolidayMark::Off) => false,
        None => matches!(date.weekday(), Weekday::Mon | Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri),
    }
}

fn rest_length(start: NaiveDate, marks: &HashMap<NaiveDate, HolidayMark>) -> i64 {
    let mut length = 0;
    let mut cursor = start;
    while length < MAX_BREAK_DAYS && !is_statutory_workday(cursor, marks) {
        length += 1;
        cursor += Duration::days(1);
    }
    length
}

fn break_names(events: &[CalendarEvent]) -> HashMap<NaiveDate, String> {
    let mut names = HashMap::new();
    for event in events {
        if !event.all_day || parse_holiday_title_mark(&event.title) != Some(HolidayMark::Off) {
            continue;
        }
        let name = holiday_title_name(&event.title);
        if name.is_empty() {
            continue;
        }
        let Some(start) = Local.timestamp_millis_opt(event.start_ms).single() else { continue };
        let first_date = start.date_naive();
        let span = (((event.end_ms - event.start_ms) as f64) / DAY_MS).round().clamp(1.0, MAX_BREAK_DAYS as f64) as i64;
        for offset in 0..span {
            let date = first_date + Duration::days(offset);
            names.entry(date).or_insert_with(|| name.clone());
        }
    }
    names
}

fn format_ymd(date: NaiveDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub(crate) fn holiday_eve(events: &[CalendarEvent], local_now: DateTime<Local>, hour: u32) -> Option<HolidayEve> {
    if local_now.hour() < hour {
        return None;
    }
    let marks = build_holiday_mark_map(events);
    let today = local_now.date_naive();
    let tomorrow = today + Duration::days(1);
    if marks.get(&tomorrow) == Some(&HolidayMark::Work) {
        return matches!(tomorrow.weekday(), Weekday::Sat | Weekday::Sun)
            .then(|| HolidayEve::Work { date: format_ymd(tomorrow) });
    }
    if !is_statutory_workday(today, &marks) || is_statutory_workday(tomorrow, &marks) {
        return None;
    }
    let length = rest_length(tomorrow, &marks);
    let covers = (0..length).any(|offset| marks.get(&(tomorrow + Duration::days(offset))) == Some(&HolidayMark::Off));
    if !covers {
        return None;
    }
    let names = break_names(events);
    let name = (0..length).find_map(|offset| names.get(&(tomorrow + Duration::days(offset))).cloned());
    Some(HolidayEve::Off { date: format_ymd(tomorrow), name, length })
}

fn format_day_title(date: NaiveDate, locale: Locale) -> String {
    match locale {
        Locale::Chinese => {
            let weekday = match date.weekday() {
                Weekday::Sun => "日",
                Weekday::Mon => "一",
                Weekday::Tue => "二",
                Weekday::Wed => "三",
                Weekday::Thu => "四",
                Weekday::Fri => "五",
                Weekday::Sat => "六",
            };
            format!("{}月{}日 周{}", date.month(), date.day(), weekday)
        }
        Locale::English => {
            let weekday = match date.weekday() {
                Weekday::Sun => "Sun",
                Weekday::Mon => "Mon",
                Weekday::Tue => "Tue",
                Weekday::Wed => "Wed",
                Weekday::Thu => "Thu",
                Weekday::Fri => "Fri",
                Weekday::Sat => "Sat",
            };
            let month = match date.month() {
                1 => "Jan",
                2 => "Feb",
                3 => "Mar",
                4 => "Apr",
                5 => "May",
                6 => "Jun",
                7 => "Jul",
                8 => "Aug",
                9 => "Sep",
                10 => "Oct",
                11 => "Nov",
                _ => "Dec",
            };
            format!("{weekday}, {month} {}", date.day())
        }
    }
}

pub(crate) fn format_holiday_eve_reminder(eve: &HolidayEve, locale: Locale) -> Reminder {
    match eve {
        HolidayEve::Work { date } => {
            let title = match locale {
                Locale::Chinese => "明天调休，要上班".to_owned(),
                Locale::English => "Make-up workday tomorrow".to_owned(),
            };
            let detail = NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .ok()
                .map(|parsed| format_day_title(parsed, locale));
            Reminder {
                id: format!("calendar.eve.{date}"),
                source: "calendar".to_owned(),
                icon: ReminderIcon::Bell,
                title,
                detail,
                snoozable: false,
                completable: false,
                owner_snoozes: false,
            }
        }
        HolidayEve::Off { date, name, length } => {
            let title = match (locale, name.as_deref()) {
                (Locale::Chinese, Some(name)) => format!("明天起{name}放假"),
                (Locale::Chinese, None) => "明天起放假".to_owned(),
                (Locale::English, Some(name)) => format!("{name} break starts tomorrow"),
                (Locale::English, None) => "Days off start tomorrow".to_owned(),
            };
            let detail = match locale {
                Locale::Chinese => format!("共 {length} 天"),
                Locale::English => format!("{length} days off"),
            };
            Reminder {
                id: format!("calendar.eve.{date}"),
                source: "calendar".to_owned(),
                icon: ReminderIcon::Coffee,
                title,
                detail: Some(detail),
                snoozable: false,
                completable: false,
                owner_snoozes: false,
            }
        }
    }
}

fn health_status_key(status: IntegrationHealthStatus) -> &'static str {
    match status {
        IntegrationHealthStatus::Ok => "ok",
        IntegrationHealthStatus::AuthFailed => "authFailed",
        IntegrationHealthStatus::NetworkFailed => "networkFailed",
        IntegrationHealthStatus::RateLimited => "rateLimited",
        IntegrationHealthStatus::ConfigError => "configError",
    }
}

fn health_status_label(status: IntegrationHealthStatus, locale: Locale) -> &'static str {
    match (locale, status) {
        (Locale::Chinese, IntegrationHealthStatus::Ok) => "正常",
        (Locale::Chinese, IntegrationHealthStatus::AuthFailed) => "认证失败",
        (Locale::Chinese, IntegrationHealthStatus::NetworkFailed) => "网络失败",
        (Locale::Chinese, IntegrationHealthStatus::RateLimited) => "被限流",
        (Locale::Chinese, IntegrationHealthStatus::ConfigError) => "配置错误",
        (Locale::English, IntegrationHealthStatus::Ok) => "Healthy",
        (Locale::English, IntegrationHealthStatus::AuthFailed) => "Auth failed",
        (Locale::English, IntegrationHealthStatus::NetworkFailed) => "Network error",
        (Locale::English, IntegrationHealthStatus::RateLimited) => "Rate limited",
        (Locale::English, IntegrationHealthStatus::ConfigError) => "Config error",
    }
}

pub(crate) fn exceeds_failure_threshold(health: &IntegrationHealth, now_ms: i64) -> bool {
    if health.status == IntegrationHealthStatus::Ok {
        return false;
    }
    if health.consecutive_failures >= FAILURE_COUNT_THRESHOLD {
        return true;
    }
    health.first_failure_at.is_some_and(|at| now_ms - at >= FAILURE_DURATION_MS)
}

pub(crate) fn failure_notice_signature(source_key: &str, health: &IntegrationHealth) -> String {
    format!(
        "{source_key}|{}|{}|{}",
        health_status_key(health.status),
        health.error_code.as_deref().unwrap_or(""),
        health.first_failure_at.unwrap_or(0)
    )
}

pub(crate) fn evaluate_health_notices(
    entries: &[HealthNoticeInput],
    now_ms: i64,
    dismissed: &BTreeMap<String, String>,
) -> HealthNoticeEvaluation {
    let mut next_dismissed = dismissed.clone();
    let mut changed = false;
    let mut to_notify = Vec::new();
    for entry in entries {
        let source_key = format!("calendar:{}", entry.source_id);
        if entry.health.status == IntegrationHealthStatus::Ok {
            if next_dismissed.remove(&source_key).is_some() {
                changed = true;
            }
            continue;
        }
        if !exceeds_failure_threshold(&entry.health, now_ms) {
            continue;
        }
        let signature = failure_notice_signature(&source_key, &entry.health);
        if next_dismissed.get(&source_key).map(String::as_str) == Some(signature.as_str()) {
            continue;
        }
        next_dismissed.insert(source_key, signature);
        changed = true;
        to_notify.push(HealthNoticeCandidate {
            source_id: entry.source_id.clone(),
            label: entry.label.clone(),
            health: entry.health.clone(),
        });
    }
    HealthNoticeEvaluation { to_notify, next_dismissed, changed }
}

pub(crate) fn format_health_reminder(candidate: &HealthNoticeCandidate, locale: Locale) -> Reminder {
    let status_label = health_status_label(candidate.health.status, locale);
    let failures = candidate.health.consecutive_failures.max(1);
    let (title, detail) = match locale {
        Locale::Chinese => (
            format!("{} 同步持续异常", candidate.label),
            format!("{status_label}（已连续失败 {failures} 次），可在设置页重试或检查配置。"),
        ),
        Locale::English => (
            format!("{} keeps failing", candidate.label),
            format!("{status_label} ({failures} consecutive failures). Retry or check its configuration in Settings."),
        ),
    };
    Reminder {
        id: format!("{HEALTH_REMINDER_PREFIX}{}", candidate.source_id),
        source: "calendar.health".to_owned(),
        icon: ReminderIcon::Flag,
        title,
        detail: Some(detail),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    }
}

pub(crate) fn next_wakeup_ms(
    events: &[CalendarEvent],
    now_ms: i64,
    prefs: &CalendarPrefs,
    next_refresh_at_ms: Option<i64>,
    local_now: DateTime<Local>,
) -> i64 {
    let mut best = next_refresh_at_ms.filter(|at| *at > now_ms).unwrap_or(now_ms + 60_000);
    if prefs.banner_enabled {
        let lead = i64::from(prefs.banner_minutes) * 60_000;
        for item in resolve_candidates(events, prefs) {
            for point in [item.event.start_ms - lead, item.event.start_ms] {
                if point > now_ms && point < best {
                    best = point;
                }
            }
        }
    }
    if prefs.holiday_eve_reminder {
        let today = local_now.date_naive();
        let target_day = if local_now.hour() < EVE_HOUR { today } else { today + Duration::days(1) };
        if let Some(naive) = target_day.and_hms_opt(EVE_HOUR, 0, 0) {
            if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
                let at = dt.timestamp_millis();
                if at > now_ms && at < best {
                    best = at;
                }
            }
        }
    }
    best.min(now_ms + 60_000)
}
