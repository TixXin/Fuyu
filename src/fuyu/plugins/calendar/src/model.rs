use fuyu_contracts_planner::calendar::Event;
use serde::{Deserialize, Serialize};

use crate::civil::{DAY_MS, MINUTE_MS, civil_from_days, day_of, days_from_civil, add_months};
use crate::ics::Window;

pub const MAX_SOURCES: usize = 8;
pub const MAX_NAME: usize = 40;
pub const ICS: &str = "ics";
pub const CALDAV: &str = "caldav";
pub const GRAPH: &str = "microsoftGraph";
pub const HOLIDAY_HOST: &str = "calendars.icloud.com";
pub const MINUTES_OFFSET: i64 = MINUTE_MS;
pub const REFRESH_MS: i64 = 15 * MINUTE_MS;
pub const STUCK_MS: i64 = 10 * MINUTE_MS;
const MAX_HELD: usize = 2_000;
const MAX_HELD_BYTES: usize = 700 * 1024;
const MAX_FIELD: usize = 200;
const MAX_LINK: usize = 600;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SubCalendar {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub url: String,
    pub host: String,
    pub username: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calendars: Vec<SubCalendar>,
}

impl Source {
    pub fn same_account(&self, other: &Source) -> bool {
        (&self.kind, &self.url, &self.host, &self.username) == (&other.kind, &other.url, &other.host, &other.username)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Problem {
    pub code: String,
    pub detail: String,
}

impl Problem {
    pub fn new(code: &str) -> Self {
        Problem { code: code.to_owned(), detail: String::new() }
    }

    pub fn with(code: &str, detail: impl Into<String>) -> Self {
        Problem { code: code.to_owned(), detail: detail.into() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub remind_minutes: i64,
    pub meetings_only: bool,
    pub format: String,
    pub hold_minutes: i64,
    pub show_title: bool,
    pub banner: bool,
    pub banner_minutes: i64,
    pub eve_reminder: bool,
    pub hide_declined: bool,
    pub ignore_free: bool,
    pub merge: bool,
    pub timed_todos: bool,
    pub fold_all_day: bool,
    pub week_numbers: bool,
    pub world_days: bool,
    pub week_start: String,
    pub domain: String,
}

pub fn pick(value: Option<i64>, allowed: &[i64], or: i64) -> i64 {
    value.filter(|value| allowed.contains(value)).unwrap_or(or)
}

pub fn clipped(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub fn read_window(now: i64, offset: i32, host: &str) -> Window {
    let shift = i64::from(offset) * MINUTE_MS;
    let (year, month, _) = civil_from_days(day_of(now + shift));
    let first = |(year, month): (i32, u32)| days_from_civil(year, month, 1) * DAY_MS - shift;
    let mut window = Window { from: first(add_months(year, month, -1)), to: first(add_months(year, month, 2)) };
    if host.eq_ignore_ascii_case(HOLIDAY_HOST) {
        window.from = window.from.min(first((year, 1)));
        window.to = window.to.max(first((year + 2, 1)));
    }
    window
}

pub fn absolute(event: &Event, offset: i32) -> Event {
    let mut event = event.clone();
    if event.all_day {
        let shift = i64::from(offset) * MINUTE_MS;
        event.start_ms -= shift;
        event.end_ms -= shift;
    }
    event
}

pub fn trim_event(event: &mut Event) {
    let cut = |text: &mut String, max: usize| {
        if let Some((at, _)) = text.char_indices().nth(max) {
            text.truncate(at);
        }
    };
    cut(&mut event.title, MAX_FIELD);
    cut(&mut event.uid, MAX_FIELD * 2);
    cut(&mut event.calendar, MAX_FIELD);
    if let Some(location) = event.location.as_mut() {
        cut(location, MAX_FIELD);
    }
    if event.meeting_link.as_ref().is_some_and(|link| link.len() > MAX_LINK) {
        event.meeting_link = None;
    }
}

fn weight(event: &Event) -> usize {
    let location = event.location.as_ref().map_or(0, String::len);
    let link = event.meeting_link.as_ref().map_or(0, String::len);
    170 + event.uid.len() + event.title.len() + event.calendar.len() + location + link
}

pub fn keep_nearest(lists: Vec<&mut Vec<Event>>, now: i64) {
    let total: usize = lists.iter().map(|list| list.len()).sum();
    let bytes: usize = lists.iter().flat_map(|list| list.iter().map(weight)).sum();
    if total <= MAX_HELD && bytes <= MAX_HELD_BYTES {
        return;
    }
    let distance = |event: &Event| if event.end_ms >= now { (event.start_ms - now).max(0) } else { (now - event.end_ms) * 4 };
    let mut ranked: Vec<(i64, usize)> = lists.iter().flat_map(|list| list.iter().map(|event| (distance(event), weight(event)))).collect();
    ranked.sort_unstable();
    let (mut room, mut left, mut limit) = (0, MAX_HELD_BYTES, -1);
    for (far, size) in ranked.into_iter().take(MAX_HELD) {
        let Some(rest) = left.checked_sub(size) else { break };
        (room, left, limit) = (room + 1, rest, far);
    }
    for list in lists {
        list.retain(|event| {
            let keep = room > 0 && distance(event) <= limit;
            room -= usize::from(keep);
            keep
        });
    }
}
