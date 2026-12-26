
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock::{DAY, HOUR, MINUTE, civil_from_days, weekday};
use crate::map::Set;

pub const MOST: usize = 100;
pub const GRACE_MS: i64 = 60_000;
pub const MOST_EVERY: i64 = 10_080;
const SCAN_DAYS: i64 = 366 * 9;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Value", into = "Written")]
pub enum Trigger {
    Once { run_at: i64 },
    Interval { every_minutes: i64, anchor_at: Option<i64> },
    Daily { hour: u32, minute: u32, weekdays: Vec<u32> },
    Cron { expr: String },
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Written {
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    every_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    anchor_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minute: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    weekdays: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expr: Option<String>,
}

impl TryFrom<Value> for Trigger {
    type Error = &'static str;

    fn try_from(written: Value) -> Result<Self, Self::Error> {
        let whole = |key: &str| written.get(key).and_then(Value::as_i64);
        let small = |value: &Value| value.as_u64().and_then(|value| u32::try_from(value).ok());
        let found = match written.get("kind").and_then(Value::as_str) {
            Some("once") => whole("runAt").map(|run_at| Trigger::Once { run_at }),
            Some("interval") => whole("everyMinutes").map(|every_minutes| Trigger::Interval { every_minutes, anchor_at: whole("anchorAt") }),
            Some("daily") => {
                let weekdays = match written.get("weekdays") {
                    None => Some(Vec::new()),
                    Some(days) => days.as_array().and_then(|days| days.iter().map(small).collect()),
                };
                let at = written.get("hour").and_then(small).zip(written.get("minute").and_then(small));
                at.zip(weekdays).map(|((hour, minute), weekdays)| Trigger::Daily { hour, minute, weekdays })
            }
            Some("cron") => written.get("expr").and_then(Value::as_str).map(|expr| Trigger::Cron { expr: expr.to_owned() }),
            _ => None,
        };
        found.ok_or("not a trigger")
    }
}

impl From<Trigger> for Written {
    fn from(trigger: Trigger) -> Self {
        let mut written = Written::default();
        let kind = match trigger {
            Trigger::Once { run_at } => {
                written.run_at = Some(run_at);
                "once"
            }
            Trigger::Interval { every_minutes, anchor_at } => {
                written.every_minutes = Some(every_minutes);
                written.anchor_at = anchor_at;
                "interval"
            }
            Trigger::Daily { hour, minute, weekdays } => {
                written.hour = Some(hour);
                written.minute = Some(minute);
                written.weekdays = weekdays;
                "daily"
            }
            Trigger::Cron { expr } => {
                written.expr = Some(expr);
                "cron"
            }
        };
        kind.clone_into(&mut written.kind);
        written
    }
}

impl Default for Trigger {
    fn default() -> Self {
        Trigger::Once { run_at: 0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OffBy {
    Run,
    User,
    Missed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    #[default]
    Done,
    Failed,
    Canceled,
    Blocked,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LastRun {
    pub at: i64,
    pub scheduled_at: Option<i64>,
    pub state: RunState,
    pub error: Option<String>,
    pub catch_up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub action_id: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub off_by: Option<OffBy>,
    pub trigger: Trigger,
    pub catch_up_missed: bool,
    pub notify_on_failure: bool,
    pub input: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_run: Option<LastRun>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            id: String::new(),
            action_id: String::new(),
            enabled: true,
            off_by: None,
            trigger: Trigger::default(),
            catch_up_missed: false,
            notify_on_failure: true,
            input: String::new(),
            created_at: 0,
            updated_at: 0,
            last_run: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cron {
    minute: u64,
    hour: u64,
    day: u64,
    month: u64,
    week: u64,
    any_day: bool,
    any_week: bool,
}

fn cron_field(token: &str, least: u64, most: u64) -> Option<u64> {
    let number = |text: &str| text.bytes().all(|b| b.is_ascii_digit()).then(|| text.parse::<u64>().ok()).flatten();
    let mut values = 0_u64;
    for piece in token.split(',') {
        let (range, step) = match piece.split_once('/') {
            Some((range, step)) => (range, Some(number(step).filter(|step| *step > 0)?)),
            None => (piece, None),
        };
        let (start, end) = if range == "*" {
            (least, most)
        } else if let Some((start, end)) = range.split_once('-') {
            (number(start)?, number(end)?)
        } else {
            let start = number(range)?;
            (start, if step.is_some() { most } else { start })
        };
        if start < least || end > most || start > end {
            return None;
        }
        let step = step.unwrap_or(1).min(64) as usize;
        for value in (start..=end).step_by(step) {
            values |= 1 << value;
        }
    }
    (values != 0).then_some(values)
}

pub fn parse_cron(expr: &str) -> Option<Cron> {
    let parts: Vec<&str> = expr.split_whitespace().collect();
    let [minute, hour, day, month, week] = parts.as_slice() else { return None };
    let days_of_week = cron_field(week, 0, 7)?;
    Some(Cron {
        minute: cron_field(minute, 0, 59)?,
        hour: cron_field(hour, 0, 23)?,
        day: cron_field(day, 1, 31)?,
        month: cron_field(month, 1, 12)?,
        week: (days_of_week | (days_of_week >> 7)) & 0x7f,
        any_day: *day == "*",
        any_week: *week == "*",
    })
}

fn has(set: u64, value: u32) -> bool {
    set & (1 << value) != 0
}

impl Cron {
    fn on(&self, days: i64) -> bool {
        let (_, month, day) = civil_from_days(days);
        if !has(self.month, month) {
            return false;
        }
        let (by_day, by_week) = (has(self.day, day), has(self.week, weekday(days)));
        match (self.any_day, self.any_week) {
            (true, true) => true,
            (true, false) => by_week,
            (false, true) => by_day,
            (false, false) => by_day || by_week,
        }
    }

    fn times(self) -> impl DoubleEndedIterator<Item = i64> {
        (0..24_u32)
            .flat_map(move |hour| (0..60_u32).map(move |minute| (hour, minute)))
            .filter(move |&(hour, minute)| has(self.hour, hour) && has(self.minute, minute))
            .map(|(hour, minute)| i64::from(hour) * HOUR + i64::from(minute) * MINUTE)
            .collect::<Vec<_>>()
            .into_iter()
    }
}

fn wanted(weekdays: &[u32], days: i64) -> bool {
    weekdays.is_empty() || weekdays.contains(&weekday(days))
}

pub fn next(trigger: &Trigger, after: i64, offset_min: i32) -> Option<i64> {
    let shift = i64::from(offset_min) * MINUTE;
    let today = (after + shift).div_euclid(DAY);
    match trigger {
        Trigger::Once { run_at } => (*run_at > after).then_some(*run_at),
        Trigger::Interval { every_minutes, anchor_at } => {
            let step = Some(*every_minutes).filter(|every| (1..=MOST_EVERY).contains(every))? * MINUTE;
            let anchor = anchor_at.unwrap_or(after);
            Some(if after < anchor { anchor } else { anchor + ((after - anchor) / step + 1) * step })
        }
        Trigger::Daily { hour, minute, weekdays } => (0..=8).map(|ahead| today + ahead).find_map(|day| {
            let at = day * DAY + i64::from(*hour) * HOUR + i64::from(*minute) * MINUTE - shift;
            (at > after && wanted(weekdays, day)).then_some(at)
        }),
        Trigger::Cron { expr } => {
            let cron = parse_cron(expr)?;
            let times: Vec<i64> = cron.times().collect();
            (0..=SCAN_DAYS).map(|ahead| today + ahead).filter(|day| cron.on(*day)).find_map(|day| times.iter().map(|time| day * DAY + time - shift).find(|at| *at > after))
        }
    }
}

pub fn prev(trigger: &Trigger, at_ms: i64, offset_min: i32) -> Option<i64> {
    let shift = i64::from(offset_min) * MINUTE;
    let today = (at_ms + shift).div_euclid(DAY);
    match trigger {
        Trigger::Once { run_at } => (*run_at <= at_ms).then_some(*run_at),
        Trigger::Interval { every_minutes, anchor_at } => {
            let step = Some(*every_minutes).filter(|every| (1..=MOST_EVERY).contains(every))? * MINUTE;
            let anchor = (*anchor_at)?;
            (at_ms >= anchor + step).then(|| anchor + (at_ms - anchor) / step * step)
        }
        Trigger::Daily { hour, minute, weekdays } => (0..=8).map(|back| today - back).find_map(|day| {
            let at = day * DAY + i64::from(*hour) * HOUR + i64::from(*minute) * MINUTE - shift;
            (at <= at_ms && wanted(weekdays, day)).then_some(at)
        }),
        Trigger::Cron { expr } => {
            let cron = parse_cron(expr)?;
            let times: Vec<i64> = cron.times().collect();
            (0..=SCAN_DAYS).map(|back| today - back).filter(|day| cron.on(*day)).find_map(|day| times.iter().rev().map(|time| day * DAY + time - shift).find(|at| *at <= at_ms))
        }
    }
}

pub fn problem(trigger: &Trigger) -> Option<&'static str> {
    match trigger {
        Trigger::Once { run_at } if *run_at <= 0 => Some("schedule.bad_time"),
        Trigger::Interval { every_minutes, .. } if !(1..=MOST_EVERY).contains(every_minutes) => Some("schedule.bad_every"),
        Trigger::Daily { hour, minute, weekdays } if *hour > 23 || *minute > 59 || weekdays.iter().any(|day| *day > 6) => Some("schedule.bad_time"),
        Trigger::Cron { expr } if parse_cron(expr).is_none() => Some("schedule.bad_cron"),
        _ => None,
    }
}

fn passed(trigger: &Trigger, now: i64) -> bool {
    matches!(trigger, Trigger::Once { run_at } if *run_at <= now)
}

fn off_when_passed(before: Option<&Schedule>, trigger: &Trigger, now: i64) -> Option<OffBy> {
    let Trigger::Once { run_at } = trigger else { return None };
    if *run_at > now {
        return None;
    }
    let ran = before.is_some_and(|before| {
        before.last_run.as_ref().is_some_and(|run| run.scheduled_at == Some(*run_at))
            || (before.off_by == Some(OffBy::Run) && before.trigger == *trigger)
    });
    Some(if ran { OffBy::Run } else { OffBy::Missed })
}

pub fn state_after_save(before: Option<&Schedule>, enabled: bool, trigger: &Trigger, now: i64) -> (bool, Option<OffBy>) {
    if enabled {
        return match off_when_passed(before, trigger, now) {
            Some(off) => (false, Some(off)),
            None => (true, None),
        };
    }
    let off = match before.filter(|before| !before.enabled) {
        Some(before) => before.off_by,
        None => Some(OffBy::User),
    };
    (false, off.map(|off| if off == OffBy::Missed && !passed(trigger, now) { OffBy::User } else { off }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub id: String,
    pub scheduled_at: i64,
    pub catch_up: bool,
}

pub struct Look<'a> {
    pub since: Option<i64>,
    pub now: i64,
    pub offset_min: i32,
    pub runnable: &'a Set<String>,
    pub known: &'a Set<String>,
    pub running: &'a Set<String>,
}

pub fn plan(schedules: &mut [Schedule], look: &Look) -> Vec<Due> {
    let now = look.now;
    for schedule in schedules.iter_mut() {
        if !schedule.enabled && schedule.off_by == Some(OffBy::Missed) && matches!(schedule.trigger, Trigger::Once { .. }) && !passed(&schedule.trigger, now) {
            schedule.enabled = true;
            schedule.off_by = None;
            schedule.updated_at = schedule.updated_at.min(now);
        }
    }
    let mut runs = Vec::new();
    for schedule in schedules.iter().filter(|schedule| schedule.enabled && look.runnable.contains(&schedule.action_id)) {
        let last = schedule.last_run.as_ref().map_or(0, |run| run.at.max(run.scheduled_at.unwrap_or(0)));
        let baseline = last.max(schedule.updated_at).max(look.since.unwrap_or(0));
        let Some(due) = prev(&schedule.trigger, now, look.offset_min).filter(|due| now > baseline && *due > baseline) else { continue };
        let late = now - due > GRACE_MS;
        if !late || schedule.catch_up_missed {
            runs.push(Due { id: schedule.id.clone(), scheduled_at: due, catch_up: late });
        }
    }
    for schedule in schedules.iter_mut() {
        let waiting = runs.iter().any(|run| run.id == schedule.id) || look.running.contains(&schedule.id);
        if !schedule.enabled || waiting || !look.known.contains(&schedule.action_id) {
            continue;
        }
        if let Some(off) = off_when_passed(Some(schedule), &schedule.trigger, now) {
            schedule.enabled = false;
            schedule.off_by = Some(off);
        }
    }
    runs
}

pub fn earliest(schedules: &[Schedule], runnable: &Set<String>, now: i64, offset_min: i32) -> Option<i64> {
    schedules
        .iter()
        .filter(|schedule| schedule.enabled && runnable.contains(&schedule.action_id))
        .filter_map(|schedule| next(&schedule.trigger, now, offset_min))
        .min()
}
