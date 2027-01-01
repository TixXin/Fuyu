use std::{collections::BTreeMap, time::Duration};

use chrono::{DateTime, Datelike, Local, Months, NaiveDate, TimeZone, Utc};
use fuyu_base::user_error::UserError;
use serde::Serialize;

use super::{
    ics::CalendarEvent,
    sources::{CalendarSource, SourceKind},
};
use crate::integration_health::IntegrationHealth;

pub const REFRESH_AFTER: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProblem {
    pub source_id: String,
    pub message: UserError,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarSnapshot {
    pub events: Vec<CalendarEvent>,
    pub problems: Vec<SourceProblem>,
    pub fetched_at: i64,
    pub from_ms: i64,
    pub to_ms: i64,
    pub source_count: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub calendar_colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub synced: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub health: BTreeMap<String, IntegrationHealth>,
    pub refresh_every_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CalendarProblem {
    source_id: String,
    reason: String,
    message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvents {
    events: Vec<CalendarEvent>,
    problems: Vec<CalendarProblem>,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    fetched_at: i64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    from_ms: i64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    to_ms: i64,
    source_count: usize,
}

impl From<CalendarSnapshot> for CalendarEvents {
    fn from(snapshot: CalendarSnapshot) -> Self {
        let problems = snapshot
            .problems
            .into_iter()
            .map(|problem| CalendarProblem { reason: reason_of(&problem.message), message: problem.message.to_string(), source_id: problem.source_id })
            .collect();
        Self {
            events: snapshot.events,
            problems,
            fetched_at: snapshot.fetched_at,
            from_ms: snapshot.from_ms,
            to_ms: snapshot.to_ms,
            source_count: snapshot.source_count,
        }
    }
}

pub fn reason_of(error: &UserError) -> String {
    serde_json::to_value(error)
        .ok()
        .and_then(|value| value.get("code").and_then(serde_json::Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "failed".to_owned())
}

pub fn window(now: DateTime<Local>) -> (DateTime<Utc>, DateTime<Utc>) {
    let midnight = |date: NaiveDate| date.and_hms_opt(0, 0, 0).and_then(|naive| Local.from_local_datetime(&naive).earliest()).unwrap_or(now);
    let first = now.date_naive().with_day(1).unwrap_or(now.date_naive());
    let start = first.checked_sub_months(Months::new(1)).unwrap_or(first);
    let end = first.checked_add_months(Months::new(2)).unwrap_or(first);
    (midnight(start).with_timezone(&Utc), midnight(end).with_timezone(&Utc))
}

pub const HOLIDAY_HOST: &str = "calendars.icloud.com";

pub fn is_holiday_host(host: &str) -> bool {
    host.eq_ignore_ascii_case(HOLIDAY_HOST)
}

pub fn is_holiday_source(source: &CalendarSource) -> bool {
    source.kind == SourceKind::Ics && is_holiday_host(&source.host)
}

pub fn holiday_window(now: DateTime<Local>) -> (DateTime<Utc>, DateTime<Utc>) {
    let year_start = |year: i32| {
        NaiveDate::from_ymd_opt(year, 1, 1)
            .and_then(|date| date.and_hms_opt(0, 0, 0))
            .and_then(|naive| Local.from_local_datetime(&naive).earliest())
            .unwrap_or(now)
            .with_timezone(&Utc)
    };
    (year_start(now.year()), year_start(now.year() + 2))
}

pub fn window_for(source: &CalendarSource, now: DateTime<Local>) -> (DateTime<Utc>, DateTime<Utc>) {
    if is_holiday_source(source) {
        let (from, to) = window(now);
        let (year_from, year_to) = holiday_window(now);
        return (from.min(year_from), to.max(year_to));
    }
    window(now)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct CalendarSourceInfo {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub host: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct CalendarSources {
    pub sources: Vec<CalendarSourceInfo>,
}

impl From<Vec<CalendarSource>> for CalendarSources {
    fn from(saved: Vec<CalendarSource>) -> Self {
        let sources = saved
            .into_iter()
            .map(|source| CalendarSourceInfo {
                kind: match source.kind {
                    SourceKind::Ics => "ics",
                    SourceKind::Caldav => "caldav",
                    SourceKind::MicrosoftGraph => "microsoftGraph",
                },
                id: source.id,
                name: source.name,
                host: source.host,
            })
            .collect();
        Self { sources }
    }
}

