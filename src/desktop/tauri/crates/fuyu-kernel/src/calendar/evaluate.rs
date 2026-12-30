use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use super::{
    alerts::{
        due_meeting_banner, evaluate_health_notices, failure_notice_signature, format_health_reminder,
        format_holiday_eve_reminder, format_meeting_reminder, holiday_eve, suppresses_health_notice,
        HealthNoticeInput, HolidayEve, EVE_HOUR, HEALTH_REMINDER_PREFIX,
    },
    ics::CalendarEvent,
    prefs::CalendarPrefs,
    snapshot::is_holiday_source,
    sources::CalendarSource,
};
use crate::{
    background::BackgroundSettings,
    integration_health::IntegrationHealth,
    locale::Locale,
    reminders::Reminder,
    settings::{Settings, CALENDAR_EVE_KEY, INTEGRATION_HEALTH_DISMISSED_KEY},
};

pub const STATE_FILE: &str = "calendar-background.json";
const MAX_REMEMBERED_MEETINGS: usize = 256;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedState {
    #[serde(default)]
    pub eve_reminded: String,
    #[serde(default)]
    pub health_dismissed: BTreeMap<String, String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Evaluation {
    pub push: Vec<Reminder>,
    pub dismiss: Vec<String>,
    pub clear_all: bool,
    pub persisted_changed: bool,
}

pub fn load_state(home: &Path, settings: &Settings) -> PersistedState {
    let mut state = std::fs::read_to_string(home.join(STATE_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<PersistedState>(&text).ok())
        .unwrap_or_default();
    if state.eve_reminded.is_empty() {
        if let Some(raw) = settings.text(CALENDAR_EVE_KEY) {
            if let Ok(saved) = serde_json::from_str::<String>(raw) {
                state.eve_reminded = saved;
            }
        }
    }
    if state.health_dismissed.is_empty() {
        if let Some(raw) = settings.text(INTEGRATION_HEALTH_DISMISSED_KEY) {
            if let Ok(saved) = serde_json::from_str::<BTreeMap<String, String>>(raw) {
                state.health_dismissed = saved
                    .into_iter()
                    .filter(|(key, _)| key.starts_with("calendar:"))
                    .collect();
            }
        }
    }
    state
}

pub fn save_state(home: &Path, state: &PersistedState) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
    fuyu_base::fs_write::replace_file(&home.join(STATE_FILE), text.as_bytes()).map_err(|error| error.to_string())
}

fn eve_date(eve: &HolidayEve) -> &str {
    match eve {
        HolidayEve::Work { date } | HolidayEve::Off { date, .. } => date.as_str(),
    }
}

pub fn todo_calendar_label(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "任务清单",
        Locale::English => "To-do",
    }
}

fn fallback_calendar_label(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "日历",
        Locale::English => "Calendar",
    }
}

fn trim_remembered(reminded: &mut HashSet<String>, links: &mut HashMap<String, String>) {
    if reminded.len() > MAX_REMEMBERED_MEETINGS {
        reminded.clear();
    }
    if links.len() > MAX_REMEMBERED_MEETINGS {
        links.clear();
    }
}

pub struct EvalContext<'a> {
    pub enabled: bool,
    pub events: &'a [CalendarEvent],
    pub sources: &'a [CalendarSource],
    pub health: &'a BTreeMap<String, IntegrationHealth>,
    pub bg: &'a BackgroundSettings,
    pub prefs: &'a CalendarPrefs,
    pub locale: Locale,
    pub now: i64,
    pub local_now: DateTime<Local>,
}

pub fn evaluate_state(
    ctx: &EvalContext<'_>,
    reminded_meetings: &mut HashSet<String>,
    meeting_links: &mut HashMap<String, String>,
    persisted: &mut PersistedState,
) -> Evaluation {
    if !ctx.enabled {
        return Evaluation { clear_all: true, ..Evaluation::default() };
    }
    let mut out = Evaluation::default();
    if ctx.prefs.banner_enabled {
        let mut loop_guard = 0;
        while loop_guard < 8 {
            let Some(due) = due_meeting_banner(ctx.events, ctx.now, ctx.prefs, reminded_meetings) else { break };
            loop_guard += 1;
            trim_remembered(reminded_meetings, meeting_links);
            reminded_meetings.insert(due.id.clone());
            if let Some(link) = due.event.meeting_link.as_deref().map(str::trim).filter(|link| !link.is_empty()) {
                meeting_links.insert(due.id.clone(), link.to_owned());
            }
            out.push.push(format_meeting_reminder(&due, ctx.bg.calendar_show_title, ctx.locale));
        }
    }
    if ctx.prefs.holiday_eve_reminder {
        if let Some(eve) = holiday_eve(ctx.events, ctx.local_now, EVE_HOUR) {
            let date = eve_date(&eve);
            if persisted.eve_reminded != date {
                persisted.eve_reminded = date.to_owned();
                out.persisted_changed = true;
                out.push.push(format_holiday_eve_reminder(&eve, ctx.locale));
            }
        }
    }
    if !ctx.health.is_empty() {
        let names: HashMap<&str, &str> = ctx.sources.iter().map(|source| (source.id.as_str(), source.name.as_str())).collect();
        let holidays: HashSet<&str> = ctx
            .sources
            .iter()
            .filter(|source| is_holiday_source(source))
            .map(|source| source.id.as_str())
            .collect();
        let fallback = fallback_calendar_label(ctx.locale);
        let mut entries = Vec::new();
        for (source_id, item) in ctx.health {
            if suppresses_health_notice(holidays.contains(source_id.as_str()), item) {
                let source_key = format!("calendar:{source_id}");
                let signature = failure_notice_signature(&source_key, item);
                if persisted.health_dismissed.get(&source_key).map(String::as_str) != Some(signature.as_str()) {
                    persisted.health_dismissed.insert(source_key, signature);
                    out.persisted_changed = true;
                    out.dismiss.push(format!("{HEALTH_REMINDER_PREFIX}{source_id}"));
                }
                continue;
            }
            entries.push(HealthNoticeInput {
                source_id: source_id.clone(),
                label: names.get(source_id.as_str()).copied().filter(|name| !name.is_empty()).unwrap_or(fallback).to_owned(),
                health: item.clone(),
            });
        }
        let eval = evaluate_health_notices(&entries, ctx.now, &persisted.health_dismissed);
        if eval.changed {
            for source_key in persisted.health_dismissed.keys() {
                if !eval.next_dismissed.contains_key(source_key) {
                    if let Some(source_id) = source_key.strip_prefix("calendar:") {
                        out.dismiss.push(format!("{HEALTH_REMINDER_PREFIX}{source_id}"));
                    }
                }
            }
            persisted.health_dismissed = eval.next_dismissed;
            out.persisted_changed = true;
        }
        for candidate in &eval.to_notify {
            out.push.push(format_health_reminder(candidate, ctx.locale));
        }
    }
    out
}

#[cfg(test)]
#[path = "evaluate_tests.rs"]
mod tests;
