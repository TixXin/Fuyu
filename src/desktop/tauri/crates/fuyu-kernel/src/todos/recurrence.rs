use serde::{Deserialize, Serialize};
use serde_json::Number;
use std::collections::{BTreeSet, HashMap};

use super::{
    calls,
    model::{is_date, ScheduledTodo, TodoItem, TodoRecurrence, TodosData},
    rollover::{add_days, civil_from_days, days_from_civil, iso_weekday, origin_entity_id, parse_ymd},
};

const MAX_RECURRENCE_INTERVAL: u32 = 365;
const MAX_RECURRENCE_REMAINING: u32 = 999;
const SOLAR_MONTH_MAX_DAYS: [u8; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const LUNAR_MONTH_MAX_DAY: u8 = 30;
const MAX_WORKDAY_SCAN: u32 = 400;
const MAX_LUNAR_YEAR_SCAN: u32 = 400;
const LUNAR_MIN_YEAR: i32 = 1900;

const LUNAR_YEARS: [u32; 201] = [
    0x04bd8, 0x04ae0, 0x0a570, 0x054d5, 0x0d260, 0x0d950, 0x16554, 0x056a0, 0x09ad0, 0x055d2,
    0x04ae0, 0x0a5b6, 0x0a4d0, 0x0d250, 0x1d255, 0x0b540, 0x0d6a0, 0x0ada2, 0x095b0, 0x14977,
    0x04970, 0x0a4b0, 0x0b4b5, 0x06a50, 0x06d40, 0x1ab54, 0x02b60, 0x09570, 0x052f2, 0x04970,
    0x06566, 0x0d4a0, 0x0ea50, 0x16a95, 0x05ad0, 0x02b60, 0x186e3, 0x092e0, 0x1c8d7, 0x0c950,
    0x0d4a0, 0x1d8a6, 0x0b550, 0x056a0, 0x1a5b4, 0x025d0, 0x092d0, 0x0d2b2, 0x0a950, 0x0b557,
    0x06ca0, 0x0b550, 0x15355, 0x04da0, 0x0a5b0, 0x14573, 0x052b0, 0x0a9a8, 0x0e950, 0x06aa0,
    0x0aea6, 0x0ab50, 0x04b60, 0x0aae4, 0x0a570, 0x05260, 0x0f263, 0x0d950, 0x05b57, 0x056a0,
    0x096d0, 0x04dd5, 0x04ad0, 0x0a4d0, 0x0d4d4, 0x0d250, 0x0d558, 0x0b540, 0x0b6a0, 0x195a6,
    0x095b0, 0x049b0, 0x0a974, 0x0a4b0, 0x0b27a, 0x06a50, 0x06d40, 0x0af46, 0x0ab60, 0x09570,
    0x04af5, 0x04970, 0x064b0, 0x074a3, 0x0ea50, 0x06b58, 0x05ac0, 0x0ab60, 0x096d5, 0x092e0,
    0x0c960, 0x0d954, 0x0d4a0, 0x0da50, 0x07552, 0x056a0, 0x0abb7, 0x025d0, 0x092d0, 0x0cab5,
    0x0a950, 0x0b4a0, 0x0baa4, 0x0ad50, 0x055d9, 0x04ba0, 0x0a5b0, 0x15176, 0x052b0, 0x0a930,
    0x07954, 0x06aa0, 0x0ad50, 0x05b52, 0x04b60, 0x0a6e6, 0x0a4e0, 0x0d260, 0x0ea65, 0x0d530,
    0x05aa0, 0x076a3, 0x096d0, 0x04afb, 0x04ad0, 0x0a4d0, 0x1d0b6, 0x0d250, 0x0d520, 0x0dd45,
    0x0b5a0, 0x056d0, 0x055b2, 0x049b0, 0x0a577, 0x0a4b0, 0x0aa50, 0x1b255, 0x06d20, 0x0ada0,
    0x14b63, 0x09370, 0x049f8, 0x04970, 0x064b0, 0x168a6, 0x0ea50, 0x06b20, 0x1a6c4, 0x0aae0,
    0x092e0, 0x0d2e3, 0x0c960, 0x0d557, 0x0d4a0, 0x0da50, 0x05d55, 0x056a0, 0x0a6d0, 0x055d4,
    0x052d0, 0x0a9b8, 0x0a950, 0x0b4a0, 0x0b6a6, 0x0ad50, 0x055a0, 0x0aba4, 0x0a5b0, 0x052b0,
    0x0b273, 0x06930, 0x07337, 0x06aa0, 0x0ad50, 0x14b55, 0x04b60, 0x0a570, 0x054e4, 0x0d160,
    0x0e968, 0x0d520, 0x0daa0, 0x16aa6, 0x056d0, 0x04ae0, 0x0a9d4, 0x0a2d0, 0x0d150, 0x0f252,
    0x0d520,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HolidayMark {
    Off,
    Work,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecurrenceConfig {
    pub holiday_aware: bool,
    pub marks: HashMap<String, HolidayMark>,
}

impl Default for RecurrenceConfig {
    fn default() -> Self {
        Self { holiday_aware: true, marks: HashMap::new() }
    }
}

impl RecurrenceConfig {
    pub fn active_marks(&self) -> Option<&HashMap<String, HolidayMark>> {
        self.holiday_aware.then_some(&self.marks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LunarParts {
    year: i32,
    month: u8,
    day: u8,
    leap: bool,
}

fn lunar_month_len(info: u32, month: u8) -> u32 {
    if (info & (0x10000 >> month)) != 0 { 30 } else { 29 }
}

fn lunar_leap_len(info: u32) -> u32 {
    if (info & 0xf) != 0 {
        if (info & 0x10000) != 0 { 30 } else { 29 }
    } else {
        0
    }
}

fn lunar_year_len(info: u32) -> u32 {
    let mut days = lunar_leap_len(info);
    for month in 1..=12 {
        days += lunar_month_len(info, month);
    }
    days
}

fn lunar_month_days(year: i32, month: u8, leap: bool) -> u32 {
    if year < LUNAR_MIN_YEAR || year >= LUNAR_MIN_YEAR + LUNAR_YEARS.len() as i32 || !(1..=12).contains(&month) {
        return 0;
    }
    let info = LUNAR_YEARS[(year - LUNAR_MIN_YEAR) as usize];
    if leap {
        if (info & 0xf) as u8 == month { lunar_leap_len(info) } else { 0 }
    } else {
        lunar_month_len(info, month)
    }
}

fn lunar_base_days() -> i64 {
    days_from_civil(1900, 1, 31)
}

fn lunar_parts(date: &str) -> Option<LunarParts> {
    let (y, m, d) = parse_ymd(date)?;
    let mut offset = days_from_civil(y, m, d) - lunar_base_days();
    if offset < 0 {
        return None;
    }
    let mut year_idx = 0usize;
    while year_idx < LUNAR_YEARS.len() {
        let len = i64::from(lunar_year_len(LUNAR_YEARS[year_idx]));
        if offset < len {
            break;
        }
        offset -= len;
        year_idx += 1;
    }
    if year_idx >= LUNAR_YEARS.len() {
        return None;
    }
    let info = LUNAR_YEARS[year_idx];
    let leap_month = (info & 0xf) as u8;
    let lunar_year = LUNAR_MIN_YEAR + year_idx as i32;
    for month in 1..=12u8 {
        let days = i64::from(lunar_month_len(info, month));
        if offset < days {
            return Some(LunarParts { year: lunar_year, month, day: (offset + 1) as u8, leap: false });
        }
        offset -= days;
        if month == leap_month {
            let ldays = i64::from(lunar_leap_len(info));
            if offset < ldays {
                return Some(LunarParts { year: lunar_year, month, day: (offset + 1) as u8, leap: true });
            }
            offset -= ldays;
        }
    }
    None
}

fn lunar_to_solar(year: i32, month: u8, day: u8, leap: bool) -> Option<String> {
    if year < LUNAR_MIN_YEAR || year >= LUNAR_MIN_YEAR + LUNAR_YEARS.len() as i32 {
        return None;
    }
    if !(1..=12).contains(&month) || !(1..=30).contains(&day) {
        return None;
    }
    let index = (year - LUNAR_MIN_YEAR) as usize;
    let mut offset: i64 = 0;
    for &info in &LUNAR_YEARS[..index] {
        offset += i64::from(lunar_year_len(info));
    }
    let info = LUNAR_YEARS[index];
    let year_leap = (info & 0xf) as u8;
    for m in 1..month {
        offset += i64::from(lunar_month_len(info, m));
        if m == year_leap {
            offset += i64::from(lunar_leap_len(info));
        }
    }
    let max_days = if leap && year_leap == month {
        offset += i64::from(lunar_month_len(info, month));
        lunar_leap_len(info)
    } else {
        lunar_month_len(info, month)
    };
    offset += i64::from(u32::from(day).min(max_days)) - 1;
    let (ny, nm, nd) = civil_from_days(lunar_base_days() + offset);
    Some(format!("{ny:04}-{nm:02}-{nd:02}"))
}

fn clamped_lunar_date(year: i32, month: u8, target_day: u8) -> Option<String> {
    let max_day = lunar_month_days(year, month, false);
    if max_day == 0 {
        return None;
    }
    lunar_to_solar(year, month, target_day.min(max_day as u8), false)
}

fn days_in_solar_month(year: i32, month: u32) -> u32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        _ => 28,
    }
}

fn clamped_month_date(year: i32, month_index_0: i32, target_day: u32) -> String {
    let y = year + month_index_0.div_euclid(12);
    let m = (month_index_0.rem_euclid(12) + 1) as u32;
    let d = target_day.min(days_in_solar_month(y, m));
    format!("{y:04}-{m:02}-{d:02}")
}

fn add_months_clamped(date: &str, months: i32) -> String {
    let Some((y, m, d)) = parse_ymd(date) else {
        return date.to_string();
    };
    clamped_month_date(y, (m as i32 - 1) + months, d)
}

fn add_lunar_years(date: &str, years: u32) -> String {
    let Some(anchor) = lunar_parts(date) else {
        return add_months_clamped(date, 12 * years as i32);
    };
    let mut cursor = match add_days(date, 1) {
        Some(next) => next,
        None => return add_months_clamped(date, 12 * years as i32),
    };
    let mut remaining = years;
    let limit = MAX_LUNAR_YEAR_SCAN.saturating_mul(years);
    for _ in 0..limit {
        let Some(lunar) = lunar_parts(&cursor) else {
            break;
        };
        if !lunar.leap && lunar.month == anchor.month && lunar.day == anchor.day.min(29) {
            let hit = if anchor.day < 30 {
                cursor.clone()
            } else if let Some(next) = add_days(&cursor, 1) {
                match lunar_parts(&next) {
                    Some(following) if !following.leap && following.month == anchor.month && following.day == 30 => next,
                    _ => cursor.clone(),
                }
            } else {
                cursor.clone()
            };
            remaining -= 1;
            if remaining == 0 {
                return hit;
            }
            cursor = match add_days(&hit, 300) {
                Some(jumped) => jumped,
                None => break,
            };
            continue;
        }
        cursor = match add_days(&cursor, 1) {
            Some(next) => next,
            None => break,
        };
    }
    add_months_clamped(date, 12 * years as i32)
}

pub fn is_statutory_workday(date: &str, marks: Option<&HashMap<String, HolidayMark>>) -> bool {
    if let Some(mark) = marks.and_then(|map| map.get(date)) {
        return matches!(mark, HolidayMark::Work);
    }
    iso_weekday(date).is_none_or(|day| day <= 5)
}

pub fn normalize_recurrence(raw: &TodoRecurrence) -> Option<TodoRecurrence> {
    let kind = match raw.kind.as_str() {
        "daily" | "workdays" | "weekly" | "monthly" | "yearly" | "lunarYearly" => raw.kind.clone(),
        _ => return None,
    };
    let interval = raw.interval.map(|v| v.clamp(1, MAX_RECURRENCE_INTERVAL)).filter(|&v| v > 1);
    let remaining = raw.remaining.map(|v| v.clamp(1, MAX_RECURRENCE_REMAINING));
    let mut weekdays = Vec::new();
    let mut month = None;
    let mut month_day = None;

    match kind.as_str() {
        "weekly" => {
            let unique: BTreeSet<u8> = raw.weekdays.iter().copied().filter(|&d| (1..=7).contains(&d)).collect();
            weekdays = unique.into_iter().collect();
        }
        "monthly" => {
            month_day = raw.month_day.filter(|&d| (1..=31).contains(&d));
        }
        "yearly" | "lunarYearly" => {
            if let Some(m) = raw.month.filter(|&m| (1..=12).contains(&m)) {
                let max_day = if kind == "yearly" {
                    SOLAR_MONTH_MAX_DAYS[(m - 1) as usize]
                } else {
                    LUNAR_MONTH_MAX_DAY
                };
                if let Some(d) = raw.month_day.filter(|&d| (1..=max_day).contains(&d)) {
                    month = Some(m);
                    month_day = Some(d);
                }
            }
        }
        _ => {}
    }

    Some(TodoRecurrence { kind, interval, remaining, weekdays, month, month_day })
}

pub fn same_recurrence_cadence(left: Option<&TodoRecurrence>, right: Option<&TodoRecurrence>) -> bool {
    match (left.and_then(normalize_recurrence), right.and_then(normalize_recurrence)) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.kind == b.kind
                && a.interval.unwrap_or(1) == b.interval.unwrap_or(1)
                && a.weekdays == b.weekdays
                && a.month == b.month
                && a.month_day == b.month_day
        }
        _ => false,
    }
}

pub fn next_recurrence(raw: &TodoRecurrence) -> Option<TodoRecurrence> {
    let mut normalized = normalize_recurrence(raw)?;
    if let Some(remaining) = normalized.remaining {
        if remaining <= 1 {
            return None;
        }
        normalized.remaining = Some(remaining - 1);
    }
    Some(normalized)
}

pub fn next_occurrence_date(
    from_date: &str,
    recurrence: &TodoRecurrence,
    marks: Option<&HashMap<String, HolidayMark>>,
) -> String {
    if !is_date(from_date) {
        return from_date.to_string();
    }
    let Some(normalized) = normalize_recurrence(recurrence) else {
        return from_date.to_string();
    };
    let interval = normalized.interval.unwrap_or(1);
    match normalized.kind.as_str() {
        "daily" => add_days(from_date, i64::from(interval)).unwrap_or_else(|| from_date.to_string()),
        "weekly" => {
            if normalized.weekdays.is_empty() {
                return add_days(from_date, 7 * i64::from(interval)).unwrap_or_else(|| from_date.to_string());
            }
            let current_iso = iso_weekday(from_date).unwrap_or(1);
            if let Some(&later) = normalized.weekdays.iter().find(|&&day| day > current_iso) {
                return add_days(from_date, i64::from(later) - i64::from(current_iso)).unwrap_or_else(|| from_date.to_string());
            }
            let monday = add_days(from_date, 1 - i64::from(current_iso)).unwrap_or_else(|| from_date.to_string());
            let first_day = normalized.weekdays[0];
            add_days(&monday, 7 * i64::from(interval) + i64::from(first_day) - 1).unwrap_or_else(|| from_date.to_string())
        }
        "monthly" => {
            let Some(target_day) = normalized.month_day else {
                return add_months_clamped(from_date, interval as i32);
            };
            let Some((y, m, _)) = parse_ymd(from_date) else {
                return from_date.to_string();
            };
            let this_month = clamped_month_date(y, m as i32 - 1, u32::from(target_day));
            if this_month.as_str() > from_date {
                return this_month;
            }
            clamped_month_date(y, (m as i32 - 1) + interval as i32, u32::from(target_day))
        }
        "yearly" => {
            let (Some(target_month), Some(target_day)) = (normalized.month, normalized.month_day) else {
                return add_months_clamped(from_date, 12 * interval as i32);
            };
            let Some((y, _, _)) = parse_ymd(from_date) else {
                return from_date.to_string();
            };
            let this_year = clamped_month_date(y, i32::from(target_month) - 1, u32::from(target_day));
            if this_year.as_str() > from_date {
                return this_year;
            }
            clamped_month_date(y + interval as i32, i32::from(target_month) - 1, u32::from(target_day))
        }
        "lunarYearly" => {
            let (Some(target_month), Some(target_day)) = (normalized.month, normalized.month_day) else {
                return add_lunar_years(from_date, interval);
            };
            let Some(parts) = lunar_parts(from_date) else {
                return add_lunar_years(from_date, interval);
            };
            if let Some(this_year) = clamped_lunar_date(parts.year, target_month, target_day) {
                if this_year.as_str() > from_date {
                    return this_year;
                }
            }
            clamped_lunar_date(parts.year + interval as i32, target_month, target_day)
                .unwrap_or_else(|| add_lunar_years(from_date, interval))
        }
        "workdays" => {
            let mut cursor = from_date.to_string();
            let mut remaining = interval;
            let limit = MAX_WORKDAY_SCAN.saturating_mul(interval);
            for _ in 0..limit {
                cursor = match add_days(&cursor, 1) {
                    Some(next) => next,
                    None => break,
                };
                if is_statutory_workday(&cursor, marks) {
                    remaining -= 1;
                    if remaining == 0 {
                        return cursor;
                    }
                }
            }
            add_days(from_date, 1).unwrap_or_else(|| from_date.to_string())
        }
        _ => from_date.to_string(),
    }
}

fn clean_token(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

pub fn has_pending_recurring_schedule(
    scheduled: &[ScheduledTodo],
    todo: &TodoItem,
    after_date: &str,
) -> bool {
    let todo_series = clean_token(todo.series_id.as_deref());
    let todo_title = todo.title.trim();
    let todo_project = clean_token(todo.project.as_deref());
    scheduled.iter().any(|item| {
        if item.date.as_str() <= after_date {
            return false;
        }
        let item_series = clean_token(item.series_id.as_deref());
        if let (Some(a), Some(b)) = (todo_series, item_series) {
            return a == b;
        }
        item.title.trim() == todo_title
            && clean_token(item.project.as_deref()) == todo_project
            && same_recurrence_cadence(item.recurrence.as_ref(), todo.recurrence.as_ref())
    })
}

fn build_next_scheduled(
    todo: &TodoItem,
    series_id: String,
    from_date: &str,
    config: &RecurrenceConfig,
    created_at: u64,
) -> Option<ScheduledTodo> {
    let recurrence = todo.recurrence.as_ref()?;
    let stepped = next_recurrence(recurrence)?;
    let next_date = next_occurrence_date(from_date, &stepped, config.active_marks());
    if !is_date(&next_date) || next_date.as_str() <= from_date {
        return None;
    }
    let id = calls::new_todo_id().ok()?;
    Some(ScheduledTodo {
        id,
        title: todo.title.clone(),
        date: next_date,
        created_at: Number::from(created_at),
        project: todo.project.clone(),
        priority: todo.priority.clone(),
        color: todo.color.clone(),
        recurrence: Some(stepped),
        deadline: None,
        carried_from: None,
        subtasks: Vec::new(),
        note: None,
        series_id: Some(series_id),
        time_of_day: todo.time_of_day.clone(),
        source: None,
        external_id: None,
        updated_at: None,
        device_id: None,
        extra: Default::default(),
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SpawnedOutcome {
    pub backfilled_todos: bool,
    pub spawned_scheduled: bool,
}

pub fn spawn_next_for_completed(
    data: &mut TodosData,
    completed_ids: &[String],
    config: &RecurrenceConfig,
    now_ms: u64,
) -> SpawnedOutcome {
    let mut outcome = SpawnedOutcome::default();
    if completed_ids.is_empty() || !is_date(&data.date) {
        return outcome;
    }
    let mut offset = 0u64;
    for target_id in completed_ids {
        let Some(index) = data.todos.iter().position(|todo| todo.id == *target_id) else {
            continue;
        };
        if !data.todos[index].completed || data.todos[index].recurrence.is_none() {
            continue;
        }
        let series_id = match clean_token(data.todos[index].series_id.as_deref()) {
            Some(existing) => existing.to_string(),
            None => {
                let assigned = origin_entity_id(&data.todos[index]).to_string();
                data.todos[index].series_id = Some(assigned.clone());
                outcome.backfilled_todos = true;
                assigned
            }
        };
        let snapshot = data.todos[index].clone();
        if has_pending_recurring_schedule(&data.scheduled, &snapshot, &data.date) {
            continue;
        }
        if let Some(next_item) = build_next_scheduled(&snapshot, series_id, &data.date, config, now_ms + offset) {
            offset += 1;
            data.scheduled.push(next_item);
            outcome.spawned_scheduled = true;
        }
    }
    if outcome.spawned_scheduled {
        calls::sort_scheduled(&mut data.scheduled);
    }
    outcome
}

pub fn withdraw_next_for_reopened(data: &mut TodosData, reopened: &[TodoItem], config: &RecurrenceConfig) -> bool {
    let before = data.scheduled.len();
    for todo in reopened {
        let Some(series_id) = clean_token(todo.series_id.as_deref()).map(str::to_owned) else {
            continue;
        };
        let Some(spawned) = build_next_scheduled(todo, series_id, &data.date, config, 0) else {
            continue;
        };
        let untouched = |item: &ScheduledTodo| {
            *item
                == ScheduledTodo {
                    id: item.id.clone(),
                    created_at: item.created_at.clone(),
                    updated_at: item.updated_at.clone(),
                    device_id: item.device_id.clone(),
                    ..spawned.clone()
                }
        };
        if let Some(index) = data.scheduled.iter().position(untouched) {
            data.scheduled.remove(index);
        }
    }
    data.scheduled.len() != before
}

pub fn spawn_left_behind(
    todos: &[TodoItem],
    existing_scheduled: &[ScheduledTodo],
    from_date: &str,
    config: &RecurrenceConfig,
    now_ms: u64,
) -> Vec<ScheduledTodo> {
    if !is_date(from_date) {
        return Vec::new();
    }
    let mut combined: Vec<ScheduledTodo> = existing_scheduled.to_vec();
    let mut created = Vec::new();
    let mut offset = 0u64;
    for todo in todos {
        if todo.completed || todo.recurrence.is_none() {
            continue;
        }
        let series_id = clean_token(todo.series_id.as_deref())
            .unwrap_or_else(|| origin_entity_id(todo))
            .to_string();
        let mut candidate = todo.clone();
        candidate.series_id = Some(series_id.clone());
        if has_pending_recurring_schedule(&combined, &candidate, from_date) {
            continue;
        }
        if let Some(next_item) = build_next_scheduled(&candidate, series_id, from_date, config, now_ms + offset) {
            offset += 1;
            combined.push(next_item.clone());
            created.push(next_item);
        }
    }
    created
}
