use std::collections::BTreeMap;

use fuyu_plugin::Env;
use fuyu_system_base::timer::Notice;
use serde::{Deserialize, Serialize};

use crate::day;
use crate::labels;
use crate::model::{Book, CountdownItem, Reminded, Settings, effective_date, years_since};

pub const MIDNIGHT: &str = "midnight";
pub const SAVE_RETRY: &str = "save-retry";

const MOST_TIMERS: usize = 200;
const UNSET: i64 = i64::MIN;
const MIN_EXPIRE_MS: i64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DueKind {
    Day,
    Ahead,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueEntry {
    pub id: String,
    pub title: String,
    pub kind: DueKind,
    pub days: i32,
    pub date: String,
    pub years: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Armed {
    pub at: i64,
    pub notice: String,
    pub rung: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub at: i64,
    pub notice: Option<Notice>,
}

pub struct Plan {
    pub set: Vec<Wanted>,
    pub cancel: Vec<String>,
}

pub fn timer_id(today: &str, item_id: &str) -> String {
    format!("remind:{today}:{item_id}")
}

pub fn parse_timer_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("remind:")?;
    rest.split_once(':')
}

pub fn occurs_on(item: &CountdownItem, date: &str) -> bool {
    effective_date(item, date) == date
}

pub fn due_entries(items: &[CountdownItem], settings: &Settings, reminded: &Reminded, today: &str) -> Vec<DueEntry> {
    let ahead = day::add(today, settings.ahead_days);
    let mut due = Vec::new();
    for item in items {
        if reminded.has(today, &item.id) {
            continue;
        }
        if settings.remind_on_day && occurs_on(item, today) {
            let years = if item.repeat { years_since(item, today) } else { 0 };
            due.push(DueEntry {
                id: item.id.clone(),
                title: item.title.clone(),
                kind: DueKind::Day,
                days: 0,
                date: today.to_owned(),
                years,
            });
        } else if settings.remind_ahead && occurs_on(item, &ahead) {
            let years = if item.repeat { years_since(item, &ahead) } else { 0 };
            due.push(DueEntry {
                id: item.id.clone(),
                title: item.title.clone(),
                kind: DueKind::Ahead,
                days: settings.ahead_days,
                date: ahead.clone(),
                years,
            });
        }
    }
    due
}

pub fn is_past_remind_time(settings: &Settings, now_ms: i64, offset_min: i32) -> bool {
    let today = day::today_from(now_ms, offset_min);
    day::wall(&today, settings.remind_hour, settings.remind_minute, offset_min).is_some_and(|at| now_ms >= at)
}

pub fn fingerprint(notice: Option<&Notice>) -> String {
    notice.map_or_else(String::new, |one| format!("{}\n{}", one.title, one.body))
}

pub fn wanted(book: &Book, settings: &Settings, env: &Env, now_ms: i64, offset_min: i32) -> Vec<Wanted> {
    let today = day::today_from(now_ms, offset_min);
    let tomorrow = day::add(&today, 1);
    let mut list = Vec::new();
    if let Some(next_midnight) = day::wall(&tomorrow, 0, 0, offset_min) {
        list.push(Wanted { id: MIDNIGHT.to_owned(), at: next_midnight + 1_000, notice: None });
    }
    let Some(remind_at) = day::wall(&today, settings.remind_hour, settings.remind_minute, offset_min) else {
        return list;
    };
    let Some(end_of_day) = day::wall(&tomorrow, 0, 0, offset_min) else {
        return list;
    };
    if now_ms < end_of_day {
        let expires = u64::try_from((end_of_day - remind_at).max(MIN_EXPIRE_MS)).ok();
        for entry in due_entries(&book.items, settings, &book.reminded, &today) {
            let (title, body) = match entry.kind {
                DueKind::Day => labels::remind_today(&entry.title, entry.years, env),
                DueKind::Ahead => labels::remind_ahead(&entry.title, entry.days, &entry.date, env),
            };
            list.push(Wanted {
                id: timer_id(&today, &entry.id),
                at: remind_at,
                notice: Some(Notice { title, body, expires_after_ms: expires, ..Notice::default() }),
            });
        }
    }
    list.truncate(MOST_TIMERS);
    list
}

pub fn forget(armed: &mut BTreeMap<String, Armed>) {
    for one in armed.values_mut().filter(|one| !one.rung) {
        one.at = UNSET;
    }
}

pub fn plan(armed: &mut BTreeMap<String, Armed>, wanted: Vec<Wanted>) -> Plan {
    let cancel: Vec<String> = armed.keys().filter(|id| wanted.iter().all(|one| &one.id != *id)).cloned().collect();
    for id in &cancel {
        armed.remove(id);
    }
    let mut set = Vec::new();
    for one in wanted {
        let fp = fingerprint(one.notice.as_ref());
        if let Some(there) = armed.get_mut(&one.id)
            && there.at == one.at
            && (there.notice == fp || there.rung)
        {
            there.notice = fp;
            continue;
        }
        armed.insert(one.id.clone(), Armed { at: one.at, notice: fp, rung: false });
        set.push(one);
    }
    Plan { set, cancel }
}
