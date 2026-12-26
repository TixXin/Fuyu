use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::agenda::{Mark, Shown, Special};
use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, day_of, weekday};
use crate::model::Prefs;

pub const STARTED_HOLD_MS: i64 = 5 * MINUTE_MS;
pub const EVE_HOUR_MS: i64 = 20 * HOUR_MS;
pub const FAILURES: u32 = 3;
pub const FAILING_MS: i64 = 30 * MINUTE_MS;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Health {
    pub failures: u32,
    pub first_ms: i64,
    pub code: String,
}

impl Health {
    pub fn failed(&mut self, code: &str, now: i64) {
        if self.failures == 0 || self.first_ms > now {
            self.first_ms = now;
        }
        self.failures = self.failures.saturating_add(1);
        self.code = code.to_owned();
    }

    pub fn persistent(&self, now: i64) -> bool {
        self.failures >= FAILURES || (self.failures > 0 && now - self.first_ms >= FAILING_MS)
    }

    pub fn signature(&self) -> String {
        format!("{}|{}", self.code, self.first_ms)
    }
}

pub fn countdown<'a>(events: &'a [Shown], prefs: &'a Prefs, quiet: &'a [String]) -> impl Iterator<Item = &'a Shown> {
    events.iter().filter(move |shown| {
        let event = &shown.event;
        let muted = !shown.calendars.is_empty() && shown.calendars.iter().all(|name| quiet.contains(name));
        !event.all_day && event.end_ms > event.start_ms && !(prefs.ignore_free && event.free) && !muted
    })
}

pub fn hold_end(prefs: &Prefs, start: i64, end: i64) -> i64 {
    match prefs.hold_minutes {
        0 => start,
        -1 => end,
        minutes => end.min(start + minutes * MINUTE_MS),
    }
}

pub fn upcoming<'a>(events: &'a [Shown], prefs: &'a Prefs, quiet: &'a [String], now: i64) -> Option<&'a Shown> {
    if prefs.remind_minutes <= 0 {
        return None;
    }
    let window = prefs.remind_minutes * MINUTE_MS;
    let mut soonest: Option<&Shown> = None;
    let mut latest: Option<&Shown> = None;
    for shown in countdown(events, prefs, quiet) {
        let event = &shown.event;
        if prefs.meetings_only && event.meeting_link.is_none() {
            continue;
        }
        if event.start_ms > now {
            if event.start_ms - now <= window && soonest.is_none_or(|known| event.start_ms < known.event.start_ms) {
                soonest = Some(shown);
            }
        } else if now < hold_end(prefs, event.start_ms, event.end_ms)
            && latest.is_none_or(|known| event.start_ms > known.event.start_ms)
        {
            latest = Some(shown);
        }
    }
    soonest.or(latest)
}

pub fn banner_window(prefs: &Prefs, start: i64, end: i64) -> (i64, i64) {
    (start - prefs.banner_minutes * MINUTE_MS, end.min(start + STARTED_HOLD_MS))
}

pub fn meeting_key(shown: &Shown) -> String {
    format!("{}:{}", shown.event.uid, shown.event.start_ms)
}

pub fn banner_due<'a>(
    events: &'a [Shown],
    prefs: &'a Prefs,
    quiet: &'a [String],
    reminded: &[(String, i64)],
    now: i64,
) -> Option<&'a Shown> {
    if !prefs.banner {
        return None;
    }
    countdown(events, prefs, quiet)
        .filter(|shown| {
            let (from, to) = banner_window(prefs, shown.event.start_ms, shown.event.end_ms);
            now >= from && now < to && !reminded.iter().any(|(key, _)| *key == meeting_key(shown))
        })
        .min_by_key(|shown| shown.event.start_ms)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Eve {
    Work { day: i64 },
    Break { day: i64, name: String, length: i64 },
}

fn off(day: i64, marks: &BTreeMap<i64, Special>) -> bool {
    match marks.get(&day) {
        Some(special) => special.mark == Mark::Off,
        None => weekday(day) >= 5,
    }
}

pub fn holiday_eve(marks: &BTreeMap<i64, Special>, local_now: i64) -> Option<Eve> {
    if local_now.rem_euclid(DAY_MS) < EVE_HOUR_MS {
        return None;
    }
    let today = day_of(local_now);
    let tomorrow = today + 1;
    if marks.get(&tomorrow).is_some_and(|special| special.mark == Mark::Work) {
        return (weekday(tomorrow) >= 5).then_some(Eve::Work { day: tomorrow });
    }
    if off(today, marks) || !off(tomorrow, marks) {
        return None;
    }
    let days: Vec<i64> = (tomorrow..tomorrow + 31).take_while(|day| off(*day, marks)).collect();
    let marked = |day: &i64| marks.get(day).filter(|special| special.mark == Mark::Off);
    let special = days.iter().find_map(marked)?;
    Some(Eve::Break { day: tomorrow, name: special.name.clone(), length: days.len() as i64 })
}

pub fn next_break(marks: &BTreeMap<i64, Special>, today: i64) -> Option<(String, i64, i64)> {
    let start = (today + 1..=today + 120).find(|day| {
        marks.get(day).is_some_and(|special| special.mark == Mark::Off) && !(off(today, marks) && off_between(today, *day, marks))
    })?;
    let mut first = start;
    while first - 1 > today && off(first - 1, marks) {
        first -= 1;
    }
    let length = (first..first + 31).take_while(|day| off(*day, marks)).count() as i64;
    Some((marks.get(&start)?.name.clone(), first - today, length))
}

fn off_between(from: i64, to: i64, marks: &BTreeMap<i64, Special>) -> bool {
    (from..to).all(|day| off(day, marks))
}

pub fn next_wake(
    events: &[Shown],
    prefs: &Prefs,
    quiet: &[String],
    health: impl Iterator<Item = Health>,
    now: i64,
    offset: i32,
) -> Option<i64> {
    let shift = i64::from(offset) * MINUTE_MS;
    let mut next: Option<i64> = None;
    let mut consider = |at: i64| {
        if at > now && next.is_none_or(|known| at < known) {
            next = Some(at);
        }
    };
    for shown in countdown(events, prefs, quiet) {
        let (start, end) = (shown.event.start_ms, shown.event.end_ms);
        if prefs.remind_minutes > 0 {
            consider(start - prefs.remind_minutes * MINUTE_MS);
            consider(start);
            consider(hold_end(prefs, start, end));
        }
        if prefs.banner {
            consider(banner_window(prefs, start, end).0);
        }
    }
    if prefs.eve_reminder && !events.is_empty() {
        let today = day_of(now + shift);
        consider(today * DAY_MS + EVE_HOUR_MS - shift);
        consider((today + 1) * DAY_MS + EVE_HOUR_MS - shift);
    }
    for health in health.filter(|health| health.failures > 0) {
        consider(health.first_ms + FAILING_MS);
    }
    next
}
