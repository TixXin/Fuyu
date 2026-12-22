use super::{
    model::{is_date, is_time_of_day, ScheduledTodo, TodoItem},
    prefs::{parse_clock_time, ReminderAlertLevel, ReminderStage, TodoPrefs},
    reminder_state::{logical_todo_time_ms, LocalClock, ReminderSeenStore},
    rollover::{days_from_civil, parse_ymd},
};
use crate::{
    locale::Locale,
    reminders::{Reminder, ReminderIcon},
};

pub const TIMED_REMINDER_SOURCE: &str = "todos";
pub const DEADLINE_REMINDER_SOURCE: &str = "todo-deadline";
pub const DUE_REMINDER_SOURCE: &str = "todo-due";
pub const WRAP_UP_REMINDER_SOURCE: &str = "todo-wrap-up";
pub const ALL_TODO_REMINDER_SOURCES: [&str; 4] = [
    TIMED_REMINDER_SOURCE,
    DEADLINE_REMINDER_SOURCE,
    DUE_REMINDER_SOURCE,
    WRAP_UP_REMINDER_SOURCE,
];

pub const TIMED_REMINDER_WINDOW_MS: i64 = 5 * 60_000;
pub const TIMED_REMINDER_STARTUP_GRACE_MS: i64 = 2 * 60_000;
pub const WRAP_UP_REMINDER_WINDOW_MS: i64 = 30 * 60_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTodoTime {
    pub hours: u8,
    pub minutes: u8,
    pub time_key: String,
    pub label: String,
}

fn take_digits(input: &str, max: usize) -> Option<(u8, &str)> {
    let count = input.bytes().take(max).take_while(u8::is_ascii_digit).count();
    if count == 0 {
        return None;
    }
    let value = input.get(..count)?.parse::<u8>().ok()?;
    Some((value, &input[count..]))
}

fn take_two_digits(input: &str) -> Option<(u8, &str)> {
    let head = input.get(..2)?;
    if !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((head.parse::<u8>().ok()?, &input[2..]))
}

fn strip_colon(input: &str) -> Option<&str> {
    input.strip_prefix(':').or_else(|| input.strip_prefix('：'))
}

fn strip_range_dash(input: &str) -> Option<&str> {
    let trimmed = input.trim_start();
    let ch = trimmed.chars().next()?;
    if matches!(ch, '-' | '~' | '～' | '–' | '—') {
        Some(trimmed[ch.len_utf8()..].trim_start())
    } else {
        None
    }
}

pub fn parse_leading_todo_time(title: &str) -> Option<ParsedTodoTime> {
    let rest = title.trim_start();
    let (hours, rest) = take_digits(rest, 2)?;
    let rest = strip_colon(rest)?;
    let (minutes, mut rest) = take_two_digits(rest)?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    if let Some(after_dash) = strip_range_dash(rest) {
        if let Some((_, after_h)) = take_digits(after_dash, 2) {
            if let Some(after_colon) = strip_colon(after_h) {
                if let Some((_, after_end)) = take_two_digits(after_colon) {
                    rest = after_end;
                }
            }
        }
    }
    let first = rest.chars().next()?;
    if !first.is_whitespace() {
        return None;
    }
    let label = rest.trim();
    if label.is_empty() {
        return None;
    }
    Some(ParsedTodoTime {
        hours,
        minutes,
        time_key: format!("{hours:02}:{minutes:02}"),
        label: label.to_string(),
    })
}

pub fn normalize_todo_time(value: &str) -> Option<String> {
    let rest = value.trim();
    let (hours, rest) = take_digits(rest, 2)?;
    let rest = strip_colon(rest)?;
    let (minutes, rest) = take_two_digits(rest)?;
    if !rest.is_empty() || hours > 23 || minutes > 59 {
        return None;
    }
    Some(format!("{hours:02}:{minutes:02}"))
}

pub fn resolve_todo_time(todo: &TodoItem) -> Option<ParsedTodoTime> {
    if let Some(raw) = todo.time_of_day.as_deref() {
        if let Some(normalized) = normalize_todo_time(raw) {
            if let Some((hours, minutes)) = parse_clock_time(&normalized) {
                let label = parse_leading_todo_time(&todo.title)
                    .map(|parsed| parsed.label)
                    .unwrap_or_else(|| todo.title.trim().to_string());
                if !label.is_empty() {
                    return Some(ParsedTodoTime {
                        hours,
                        minutes,
                        time_key: normalized,
                        label,
                    });
                }
            }
        }
    }
    parse_leading_todo_time(&todo.title)
}

fn diff_days(from_date: &str, to_date: &str) -> Option<i64> {
    let (fy, fm, fd) = parse_ymd(from_date)?;
    let (ty, tm, td) = parse_ymd(to_date)?;
    Some(days_from_civil(ty, tm, td) - days_from_civil(fy, fm, fd))
}

fn ceil_minutes(delta_ms: i64) -> i64 {
    if delta_ms <= 0 {
        0
    } else {
        (delta_ms + 59_999) / 60_000
    }
}

fn ahead_text(locale: Locale, minutes: i64) -> String {
    match locale {
        Locale::Chinese => format!("{minutes} 分钟后"),
        Locale::English => format!("In {minutes} min"),
    }
}

fn due_now_text(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "时间到了".to_string(),
        Locale::English => "Due now".to_string(),
    }
}

fn overdue_minutes_text(locale: Locale, minutes: i64) -> String {
    match locale {
        Locale::Chinese => format!("已超时 {minutes} 分钟"),
        Locale::English => format!("{minutes} min overdue"),
    }
}

fn deadline_today_text(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "待办今天截止".to_string(),
        Locale::English => "Task due today".to_string(),
    }
}

fn deadline_tomorrow_text(locale: Locale) -> String {
    match locale {
        Locale::Chinese => "待办明天截止".to_string(),
        Locale::English => "Task due tomorrow".to_string(),
    }
}

fn deadline_approaching_text(locale: Locale, days: i64) -> String {
    match locale {
        Locale::Chinese => format!("待办还有 {days} 天截止"),
        Locale::English => format!("Task due in {days} days"),
    }
}

fn deadline_overdue_text(locale: Locale, days: i64) -> String {
    match locale {
        Locale::Chinese => format!("待办已逾期 {days} 天"),
        Locale::English => format!("Task {days}d overdue"),
    }
}

fn wrap_up_text(locale: Locale, open_count: usize) -> String {
    match locale {
        Locale::Chinese => format!("今天还有 {open_count} 件没做完"),
        Locale::English => {
            if open_count == 1 {
                "1 task still open today".to_string()
            } else {
                format!("{open_count} tasks still open today")
            }
        }
    }
}

fn due_scheduled_title(locale: Locale, priority: Option<&str>) -> String {
    let high = priority == Some("high");
    match (locale, high) {
        (Locale::Chinese, true) => "高优先级待办今天到期".to_string(),
        (Locale::Chinese, false) => "已安排的待办今天到期".to_string(),
        (Locale::English, true) => "High-priority task due today".to_string(),
        (Locale::English, false) => "Scheduled task due today".to_string(),
    }
}

pub fn staged_timed_reminder_key(date: &str, todo_id: &str, time_key: &str, stage: ReminderStage) -> String {
    format!("{TIMED_REMINDER_SOURCE}:{date}:{todo_id}:{time_key}:{}", stage.as_str())
}

pub fn staged_deadline_reminder_key(date: &str, todo_id: &str, deadline: &str, stage: ReminderStage) -> String {
    format!("{DEADLINE_REMINDER_SOURCE}:{date}:{todo_id}:{deadline}:{}", stage.as_str())
}

pub fn due_reminder_id(todo: &ScheduledTodo) -> String {
    format!("{DUE_REMINDER_SOURCE}:{}:{}", todo.date, todo.id)
}

pub fn wrap_up_reminder_key(date: &str) -> String {
    format!("{WRAP_UP_REMINDER_SOURCE}:{date}")
}

#[expect(clippy::too_many_arguments, reason = "Pure timed reminder collection receives clock, time, prefs, seen store, and locale.")]
pub fn collect_staged_timed_reminders(
    clock: &impl LocalClock,
    date: &str,
    todos: &[TodoItem],
    now_ms: i64,
    booted_at_ms: i64,
    prefs: &TodoPrefs,
    seen: &mut ReminderSeenStore,
    locale: Locale,
) -> Vec<Reminder> {
    if !prefs.timed_reminder_enabled || !is_date(date) {
        return Vec::new();
    }
    let mut entries = Vec::new();
    let stages = [ReminderStage::Approaching, ReminderStage::Due, ReminderStage::Overdue];

    for todo in todos {
        if todo.completed {
            continue;
        }
        let Some(parsed) = resolve_todo_time(todo) else {
            continue;
        };
        let Some(scheduled_ms) = logical_todo_time_ms(clock, date, parsed.hours, parsed.minutes, prefs.day_start_hour) else {
            continue;
        };
        let approaching_start_ms = scheduled_ms - i64::from(prefs.timed_approaching_minutes) * 60_000;
        let overdue_start_ms = scheduled_ms + i64::from(prefs.timed_overdue_minutes) * 60_000;

        for stage in stages {
            if prefs.alert_level(stage) != ReminderAlertLevel::Strong {
                continue;
            }
            let key = staged_timed_reminder_key(date, &todo.id, &parsed.time_key, stage);
            if seen.has(date, &key) {
                continue;
            }
            let stage_start_ms = match stage {
                ReminderStage::Approaching => approaching_start_ms,
                ReminderStage::Due => scheduled_ms,
                ReminderStage::Overdue => overdue_start_ms,
            };
            let stage_end_ms = match stage {
                ReminderStage::Approaching => scheduled_ms,
                ReminderStage::Due => {
                    if prefs.overdue_alert_level == ReminderAlertLevel::Strong {
                        overdue_start_ms.min(scheduled_ms + TIMED_REMINDER_WINDOW_MS)
                    } else {
                        scheduled_ms + TIMED_REMINDER_WINDOW_MS
                    }
                }
                ReminderStage::Overdue => overdue_start_ms + TIMED_REMINDER_WINDOW_MS,
            };
            let grace_anchor_ms = match stage {
                ReminderStage::Overdue => overdue_start_ms,
                _ => scheduled_ms,
            };
            if grace_anchor_ms < booted_at_ms - TIMED_REMINDER_STARTUP_GRACE_MS {
                seen.add(date, &key);
                continue;
            }
            if now_ms < stage_start_ms || now_ms >= stage_end_ms {
                continue;
            }
            seen.add(date, &key);
            let detail = match stage {
                ReminderStage::Approaching => ahead_text(locale, ceil_minutes(scheduled_ms - now_ms).max(1)),
                ReminderStage::Due => due_now_text(locale),
                ReminderStage::Overdue => overdue_minutes_text(locale, ((now_ms - scheduled_ms) / 60_000).max(1)),
            };
            entries.push(Reminder {
                id: key,
                source: TIMED_REMINDER_SOURCE.to_string(),
                icon: ReminderIcon::Bell,
                title: todo.title.clone(),
                detail: Some(detail),
                snoozable: true,
                completable: true,
                owner_snoozes: false,
            });
        }
    }
    entries
}

pub fn collect_staged_deadline_reminders(
    date: &str,
    todos: &[TodoItem],
    prefs: &TodoPrefs,
    seen: &mut ReminderSeenStore,
    locale: Locale,
) -> Vec<Reminder> {
    if !prefs.deadline_reminder_enabled || !is_date(date) {
        return Vec::new();
    }
    let mut entries = Vec::new();
    for todo in todos {
        if todo.completed {
            continue;
        }
        let Some(deadline) = todo.deadline.as_deref().filter(|value| is_date(value)) else {
            continue;
        };
        let Some(days_left) = diff_days(date, deadline) else {
            continue;
        };
        let stage = if days_left <= -i64::from(prefs.deadline_overdue_days) {
            Some(ReminderStage::Overdue)
        } else if days_left == 0 {
            Some(ReminderStage::Due)
        } else if days_left > 0 && days_left <= i64::from(prefs.deadline_approaching_days) {
            Some(ReminderStage::Approaching)
        } else {
            None
        };
        let Some(stage) = stage else {
            continue;
        };
        if prefs.alert_level(stage) != ReminderAlertLevel::Strong {
            continue;
        }
        let key = staged_deadline_reminder_key(date, &todo.id, deadline, stage);
        if seen.has(date, &key) {
            continue;
        }
        seen.add(date, &key);
        let title = match stage {
            ReminderStage::Due => deadline_today_text(locale),
            ReminderStage::Approaching => {
                if days_left == 1 {
                    deadline_tomorrow_text(locale)
                } else {
                    deadline_approaching_text(locale, days_left)
                }
            }
            ReminderStage::Overdue => deadline_overdue_text(locale, -days_left),
        };
        entries.push(Reminder {
            id: key,
            source: DEADLINE_REMINDER_SOURCE.to_string(),
            icon: ReminderIcon::Bell,
            title,
            detail: Some(todo.title.clone()),
            snoozable: true,
            completable: true,
            owner_snoozes: false,
        });
    }
    entries
}

#[expect(clippy::too_many_arguments, reason = "Pure wrap-up reminder evaluation receives clock, time, prefs, seen store, and locale.")]
pub fn collect_wrap_up_reminder(
    clock: &impl LocalClock,
    date: &str,
    todos: &[TodoItem],
    now_ms: i64,
    armed_at_ms: i64,
    prefs: &TodoPrefs,
    seen: &mut ReminderSeenStore,
    locale: Locale,
) -> Option<Reminder> {
    if !prefs.wrap_up_reminder_enabled {
        return None;
    }
    let (hours, minutes) = parse_clock_time(&prefs.wrap_up_reminder_time)?;
    let target_ms = logical_todo_time_ms(clock, date, hours, minutes, prefs.day_start_hour)?;
    let id = wrap_up_reminder_key(date);
    if seen.has(date, &id) || now_ms < target_ms {
        return None;
    }
    seen.add(date, &id);
    if target_ms < armed_at_ms - TIMED_REMINDER_STARTUP_GRACE_MS || now_ms >= target_ms + WRAP_UP_REMINDER_WINDOW_MS {
        return None;
    }
    let open_count = todos.iter().filter(|todo| !todo.completed).count();
    if open_count == 0 {
        return None;
    }
    Some(Reminder {
        id,
        source: WRAP_UP_REMINDER_SOURCE.to_string(),
        icon: ReminderIcon::Bell,
        title: wrap_up_text(locale, open_count),
        detail: None,
        snoozable: true,
        completable: false,
        owner_snoozes: false,
    })
}

pub fn collect_due_scheduled_reminders(
    current_date: &str,
    due: &[ScheduledTodo],
    prefs: &TodoPrefs,
    seen: &mut ReminderSeenStore,
    locale: Locale,
) -> Vec<Reminder> {
    seen.prune(current_date);
    let mut reminders = Vec::new();
    for todo in due {
        let id = due_reminder_id(todo);
        if !prefs.due_reminder_covers(todo.priority.as_deref()) || seen.has(current_date, &id) {
            continue;
        }
        seen.add(current_date, &id);
        reminders.push(Reminder {
            id,
            source: DUE_REMINDER_SOURCE.to_string(),
            icon: ReminderIcon::Flag,
            title: due_scheduled_title(locale, todo.priority.as_deref()),
            detail: Some(todo.title.clone()),
            snoozable: true,
            completable: false,
            owner_snoozes: false,
        });
    }
    reminders
}

pub fn next_todo_alert_boundary_ms(
    clock: &impl LocalClock,
    todos: &[TodoItem],
    today: &str,
    now_ms: i64,
    prefs: &TodoPrefs,
) -> Option<i64> {
    if !prefs.timed_reminder_enabled || !is_date(today) || !prefs.has_strong_stage() {
        return None;
    }
    let mut next_ms: Option<i64> = None;
    for todo in todos {
        if todo.completed {
            continue;
        }
        let Some(parsed) = resolve_todo_time(todo) else {
            continue;
        };
        let Some(scheduled_ms) = logical_todo_time_ms(clock, today, parsed.hours, parsed.minutes, prefs.day_start_hour) else {
            continue;
        };
        let boundaries = [
            scheduled_ms - i64::from(prefs.timed_approaching_minutes) * 60_000,
            scheduled_ms,
            scheduled_ms + i64::from(prefs.timed_overdue_minutes) * 60_000,
        ];
        for candidate in boundaries {
            if candidate > now_ms && next_ms.is_none_or(|best| candidate < best) {
                next_ms = Some(candidate);
            }
        }
    }
    next_ms
}

pub fn next_reminder_wake_ms(
    clock: &impl LocalClock,
    todos: &[TodoItem],
    logical_date: &str,
    now_ms: i64,
    prefs: &TodoPrefs,
) -> i64 {
    let mut wake_at = clock.next_day_boundary_ms(now_ms, prefs.day_start_hour);
    if is_date(logical_date) {
        if let Some(boundary) = next_todo_alert_boundary_ms(clock, todos, logical_date, now_ms, prefs) {
            if boundary > now_ms {
                wake_at = wake_at.min(boundary);
            }
        }
        if prefs.wrap_up_reminder_enabled {
            if let Some((hours, minutes)) = parse_clock_time(&prefs.wrap_up_reminder_time) {
                if let Some(target_ms) = logical_todo_time_ms(clock, logical_date, hours, minutes, prefs.day_start_hour) {
                    if target_ms > now_ms {
                        wake_at = wake_at.min(target_ms);
                    }
                }
            }
        }
    }
    wake_at
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleResult {
    pub reminders: Vec<Reminder>,
    pub next_wake_ms: i64,
}

#[expect(clippy::too_many_arguments, reason = "Pure reminder evaluation takes clock, time, prefs, seen store, and locale explicitly.")]
pub fn evaluate_cycle(
    clock: &impl LocalClock,
    current_todo_date: &str,
    todos: &[TodoItem],
    now_ms: i64,
    booted_at_ms: i64,
    wrap_up_armed_at_ms: i64,
    prefs: &TodoPrefs,
    seen: &mut ReminderSeenStore,
    locale: Locale,
) -> CycleResult {
    let live_date = clock.logical_date(now_ms, prefs.day_start_hour);
    seen.prune(&live_date);
    let is_current_day = current_todo_date == live_date;

    let mut reminders = Vec::new();
    if prefs.has_staged_popup_stage() {
        if is_current_day {
            reminders.extend(collect_staged_timed_reminders(
                clock,
                current_todo_date,
                todos,
                now_ms,
                booted_at_ms,
                prefs,
                seen,
                locale,
            ));
        }
        reminders.extend(collect_staged_deadline_reminders(
            current_todo_date,
            todos,
            prefs,
            seen,
            locale,
        ));
    }
    if is_current_day {
        if let Some(wrap_up) = collect_wrap_up_reminder(
            clock,
            current_todo_date,
            todos,
            now_ms,
            wrap_up_armed_at_ms,
            prefs,
            seen,
            locale,
        ) {
            reminders.push(wrap_up);
        }
    }

    let wake_date = if is_current_day { current_todo_date } else { &live_date };
    let next_wake_ms = next_reminder_wake_ms(clock, todos, wake_date, now_ms, prefs);
    CycleResult { reminders, next_wake_ms }
}

fn strip_optional_stage(value: &str) -> &str {
    for suffix in [":approaching", ":due", ":overdue"] {
        if let Some(stripped) = value.strip_suffix(suffix) {
            return stripped;
        }
    }
    value
}

pub fn is_settled(reminder: &Reminder, current_date: &str, todos: &[TodoItem]) -> bool {
    if !ALL_TODO_REMINDER_SOURCES.contains(&reminder.source.as_str()) {
        return false;
    }
    let day = reminder.id.split(':').nth(1).filter(|day| is_date(day));
    if reminder.source == WRAP_UP_REMINDER_SOURCE {
        return day.is_some_and(|day| day < current_date || (day == current_date && todos.iter().all(|todo| todo.completed)));
    }
    let due = reminder.id.strip_prefix(DUE_REMINDER_SOURCE).and_then(|rest| rest.strip_prefix(':'));
    let todo_id = match due {
        Some(rest) => rest.get(11..),
        None => todo_id_for_reminder(&reminder.id),
    };
    let Some(todo_id) = todo_id.filter(|id| !id.is_empty()) else {
        return false;
    };
    match todos.iter().find(|todo| todo.id == todo_id) {
        Some(todo) => todo.completed,
        None => day.is_some_and(|day| day <= current_date),
    }
}

pub fn todo_id_for_reminder(id: &str) -> Option<&str> {
    if let Some(rest) = id.strip_prefix("todos:") {
        let date = rest.get(..10)?;
        if !is_date(date) || rest.as_bytes().get(10) != Some(&b':') {
            return None;
        }
        let body = strip_optional_stage(rest.get(11..)?);
        let split = body.len().checked_sub(6)?;
        if split == 0 || !body.is_char_boundary(split) || body.as_bytes().get(split) != Some(&b':') {
            return None;
        }
        let time = body.get(split + 1..)?;
        if !is_time_of_day(time) {
            return None;
        }
        return body.get(..split).filter(|todo_id| !todo_id.is_empty());
    }
    if let Some(rest) = id.strip_prefix("todo-deadline:") {
        let date = rest.get(..10)?;
        if !is_date(date) || rest.as_bytes().get(10) != Some(&b':') {
            return None;
        }
        let body = strip_optional_stage(rest.get(11..)?);
        let split = body.len().checked_sub(11)?;
        if split == 0 || !body.is_char_boundary(split) || body.as_bytes().get(split) != Some(&b':') {
            return None;
        }
        let deadline = body.get(split + 1..)?;
        if !is_date(deadline) {
            return None;
        }
        return body.get(..split).filter(|todo_id| !todo_id.is_empty());
    }
    None
}
