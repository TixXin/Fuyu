use std::{collections::BTreeSet, fs, io, path::Path, time::Duration};

use fuyu_platform::elapsed::Moment;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::reminders::{ReminderAction, SNOOZE_MS};

pub const FILE_NAME: &str = "timer-standby.json";
pub const START_GRACE: Duration = Duration::from_secs(20);
pub const READY_GRACE: Duration = Duration::from_secs(3);
const TIMERS_FORMAT: u64 = 1;
const MAX_TIMERS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RingingTimer {
    pub id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StandbyTimer {
    pub id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub duration_ms: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub due_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum StandbyOutcome {
    Rung,
    Snoozed,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StandbyRecord {
    pub id: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub duration_ms: u64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub due_at: i64,
    pub outcome: StandbyOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    pub clock: Moment,
    pub wall: i64,
}

#[derive(Debug, Clone)]
struct Alarm {
    timer: StandbyTimer,
    due: Duration,
    missed: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rung {
    pub timers: Vec<RingingTimer>,
    pub aloud: bool,
}

#[derive(Debug, Default)]
pub struct Standby {
    alarms: Vec<Alarm>,
    ringing: Vec<RingingTimer>,
    drawn_here: BTreeSet<String>,
    owed_sound: BTreeSet<String>,
    records: Vec<StandbyRecord>,
    away: Option<Duration>,
    ready: Option<Duration>,
    heard: bool,
}

fn reached(due_at: i64, now: Now) -> Duration {
    let left = Duration::from_millis(due_at.saturating_sub(now.wall).unsigned_abs());
    if due_at >= now.wall {
        now.clock.real.saturating_add(left)
    } else {
        now.clock.real.saturating_sub(left)
    }
}

fn saved_countdowns(text: &str) -> Vec<StandbyTimer> {
    let Ok(file) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    if file["version"].as_u64() != Some(TIMERS_FORMAT) {
        return Vec::new();
    }
    let timers = file["timers"].as_array().map(Vec::as_slice).unwrap_or_default();
    timers
        .iter()
        .filter(|timer| timer["kind"] == "countdown" && timer["alerted"] != true && timer["hidden"] != true)
        .filter_map(|timer| {
            let duration_ms = timer["durationMs"].as_u64()?;
            let left = i64::try_from(duration_ms).ok()?.checked_sub(timer["elapsedMs"].as_i64()?)?;
            let due_at = timer["runningSince"].as_i64()?.checked_add(left)?;
            Some(StandbyTimer { id: timer["id"].as_str().filter(|id| !id.is_empty())?.to_owned(), duration_ms, due_at })
        })
        .take(MAX_TIMERS)
        .collect()
}

impl Standby {
    pub fn read_records(&mut self, path: &Path) {
        self.records = fs::read(path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
    }

    pub fn write_records(&self, path: &Path) -> io::Result<()> {
        if self.records.is_empty() {
            return match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let text = serde_json::to_vec(&self.records).map_err(io::Error::other)?;
        fuyu_base::fs_write::replace_file(path, &text)
    }

    pub fn load(&mut self, saved: &str, now: Now) {
        if self.heard {
            return;
        }
        self.alarms.clear();
        for mut timer in saved_countdowns(saved) {
            match self.records.iter().find(|record| record.id == timer.id) {
                Some(record) if record.outcome == StandbyOutcome::Removed => continue,
                Some(record) => timer = StandbyTimer { duration_ms: record.duration_ms, due_at: record.due_at, ..timer },
                None => {}
            }
            let missed = timer.due_at <= now.wall;
            self.alarms.push(Alarm { due: reached(timer.due_at, now), timer, missed });
        }
    }

    pub fn plugin_away(&mut self, now: Now) {
        self.away.get_or_insert(now.clock.real);
        self.ready = None;
    }

    pub fn host_ready(&mut self, now: Now) {
        if self.away.is_some() {
            self.ready = Some(now.clock.real);
        }
    }

    pub fn is_away(&self) -> bool {
        self.away.is_some()
    }

    fn patience_ends(&self) -> Option<Duration> {
        let away = self.away?.saturating_add(START_GRACE);
        Some(self.ready.map_or(away, |ready| ready.saturating_add(READY_GRACE).min(away)))
    }

    pub fn next(&self) -> Option<Duration> {
        let patience_ends = self.patience_ends()?;
        self.alarms.iter().map(|alarm| alarm.due.max(patience_ends)).min()
    }

    pub fn forget(&mut self) {
        self.alarms.clear();
    }

    pub fn ring(&mut self, now: Now) -> Option<Rung> {
        if self.next()? > now.clock.real {
            return None;
        }
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.alarms).into_iter().partition(|alarm| alarm.due <= now.clock.real);
        self.alarms = later;
        let aloud = due.iter().any(|alarm| !alarm.missed);
        for Alarm { timer, .. } in due {
            self.drawn_here.insert(timer.id.clone());
            self.ringing.retain(|ringing| ringing.id != timer.id);
            self.ringing.push(RingingTimer { id: timer.id.clone(), duration_ms: timer.duration_ms });
            self.record(timer, StandbyOutcome::Rung);
        }
        Some(Rung { timers: self.ringing.clone(), aloud })
    }

    fn record(&mut self, timer: StandbyTimer, outcome: StandbyOutcome) {
        self.records.retain(|record| record.id != timer.id);
        self.records.push(StandbyRecord { id: timer.id, duration_ms: timer.duration_ms, due_at: timer.due_at, outcome });
    }

    pub fn acted(&mut self, id: &str, action: ReminderAction, now: Now) -> bool {
        if self.away.is_none() {
            return false;
        }
        let Some(at) = self.ringing.iter().position(|timer| timer.id == id) else { return false };
        let RingingTimer { id, duration_ms } = self.ringing.remove(at);
        self.drawn_here.remove(&id);
        if action != ReminderAction::Snooze {
            self.record(StandbyTimer { id, duration_ms, due_at: now.wall }, StandbyOutcome::Removed);
            return true;
        }
        let timer = StandbyTimer { id, duration_ms: duration_ms + SNOOZE_MS.unsigned_abs(), due_at: now.wall + SNOOZE_MS };
        self.alarms.push(Alarm { due: reached(timer.due_at, now), timer: timer.clone(), missed: false });
        self.record(timer, StandbyOutcome::Snoozed);
        true
    }

    pub fn check_in(&mut self, timers: Vec<StandbyTimer>, merged: &[String], now: Now) -> Vec<StandbyRecord> {
        self.plugin_is_back();
        self.records.retain(|record| !merged.contains(&record.id));
        let before = std::mem::take(&mut self.alarms);
        for Alarm { timer, due, missed } in before {
            if !missed && due <= now.clock.real && !self.ringing.iter().any(|ringing| ringing.id == timer.id) {
                self.owed_sound.insert(timer.id);
            }
        }
        for timer in timers.into_iter().take(MAX_TIMERS) {
            let Some(timer) = self.as_recorded(timer) else { continue };
            let due = reached(timer.due_at, now);
            let missed = due <= now.clock.real && !self.owed_sound.contains(&timer.id);
            self.alarms.push(Alarm { timer, due, missed });
        }
        self.records.clone()
    }

    fn plugin_is_back(&mut self) {
        self.heard = true;
        self.away = None;
        self.ready = None;
        self.drawn_here.clear();
    }

    fn as_recorded(&mut self, timer: StandbyTimer) -> Option<StandbyTimer> {
        let Some(at) = self.records.iter().position(|record| record.id == timer.id) else { return Some(timer) };
        let record = &self.records[at];
        if timer.duration_ms > record.duration_ms {
            self.records.remove(at);
            return Some(timer);
        }
        (record.outcome == StandbyOutcome::Snoozed).then_some(StandbyTimer { duration_ms: record.duration_ms, due_at: record.due_at, ..timer })
    }

    pub fn plugin_rings(&mut self, timers: Vec<RingingTimer>, fresh: bool) -> Rung {
        self.plugin_is_back();
        let known: BTreeSet<&str> = self.ringing.iter().map(|timer| timer.id.as_str()).collect();
        let settled = |id: &str| self.records.iter().any(|record| record.id == id && record.outcome != StandbyOutcome::Rung);
        let came_due = |id: &str| self.owed_sound.contains(id) || self.alarms.iter().any(|alarm| alarm.timer.id == id && !alarm.missed);
        let timers: Vec<RingingTimer> = timers.into_iter().filter(|timer| !settled(&timer.id)).collect();
        let aloud = timers.iter().any(|timer| !known.contains(timer.id.as_str()) && (fresh || came_due(&timer.id)));
        self.owed_sound.clear();
        self.ringing.clone_from(&timers);
        Rung { timers, aloud }
    }

    pub fn drawn_here(&self) -> &BTreeSet<String> {
        &self.drawn_here
    }

    pub fn record_count(&self) -> usize {
        self.records.len()
    }
}

#[cfg(test)]
#[path = "standby_tests.rs"]
mod tests;
