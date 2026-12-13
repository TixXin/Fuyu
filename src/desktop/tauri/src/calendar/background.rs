use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::{
    alerts::{
        due_meeting_banner, evaluate_health_notices, format_health_reminder, format_holiday_eve_reminder,
        format_meeting_reminder, holiday_eve, next_wakeup_ms, resolve_join_target, HealthNoticeInput, HolidayEve,
        EVE_HOUR, HEALTH_REMINDER_PREFIX, MEETING_REMINDER_PREFIX,
    },
    ics::CalendarEvent,
    prefs::{normalize_remind_minutes, todo_events, CalendarPrefs, TodoInput},
    sources::{self, CalendarSource},
    sync, CalendarSnapshot, REFRESH_AFTER,
};
use crate::{
    integration_health::IntegrationHealth,
    kernel::{
        self,
        background::BackgroundSettings,
        events::Target,
        outlet,
        reminders::{Reminder, ReminderAction},
        settings::{Settings, CALENDAR_EVE_KEY, CALENDAR_PREFS_KEY, INTEGRATION_HEALTH_DISMISSED_KEY, Stored},
        Locale,
    },
    plugin_kernel::builtins,
};

pub(crate) const STATE_FILE: &str = "calendar-background.json";
pub(crate) const EVENTS_UPDATED_EVENT: &str = "calendar-events-updated";
const PLUGIN_ID: &str = "calendar";
const TODOS_PLUGIN_ID: &str = "todos";
const MAX_REMEMBERED_MEETINGS: usize = 256;
const MIN_SLEEP_MS: u64 = 100;
const MAX_SLEEP_MS: u64 = 60_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersistedState {
    #[serde(default)]
    pub(crate) eve_reminded: String,
    #[serde(default)]
    pub(crate) health_dismissed: BTreeMap<String, String>,
}

#[derive(Default)]
struct Runtime {
    snapshot: CalendarSnapshot,
    sources: Vec<CalendarSource>,
    last_refresh_at_ms: i64,
    reminded_meetings: HashSet<String>,
    meeting_links: HashMap<String, String>,
    persisted: PersistedState,
    cleared_when_disabled: bool,
    refresh_requested: bool,
    rung: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Evaluation {
    pub(crate) push: Vec<Reminder>,
    pub(crate) dismiss: Vec<String>,
    pub(crate) clear_all: bool,
    pub(crate) persisted_changed: bool,
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static BELL: Condvar = Condvar::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

fn lock() -> MutexGuard<'static, Runtime> {
    runtime().lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub(crate) fn load_state(home: &Path, settings: &Settings) -> PersistedState {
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

pub(crate) fn save_state(home: &Path, state: &PersistedState) -> Result<(), String> {
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(&home.join(STATE_FILE), text.as_bytes()).map_err(|error| error.to_string())
}

fn eve_date(eve: &HolidayEve) -> &str {
    match eve {
        HolidayEve::Work { date } | HolidayEve::Off { date, .. } => date.as_str(),
    }
}

fn todo_calendar_label(locale: Locale) -> &'static str {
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

pub(crate) struct EvalContext<'a> {
    pub(crate) enabled: bool,
    pub(crate) events: &'a [CalendarEvent],
    pub(crate) sources: &'a [CalendarSource],
    pub(crate) health: &'a BTreeMap<String, IntegrationHealth>,
    pub(crate) bg: &'a BackgroundSettings,
    pub(crate) prefs: &'a CalendarPrefs,
    pub(crate) locale: Locale,
    pub(crate) now: i64,
    pub(crate) local_now: DateTime<Local>,
}

pub(crate) fn evaluate_state(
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
        let fallback = fallback_calendar_label(ctx.locale);
        let entries: Vec<HealthNoticeInput> = ctx
            .health
            .iter()
            .map(|(source_id, item)| HealthNoticeInput {
                source_id: source_id.clone(),
                label: names.get(source_id.as_str()).copied().filter(|name| !name.is_empty()).unwrap_or(fallback).to_owned(),
                health: item.clone(),
            })
            .collect();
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

fn combined_events(base: &[CalendarEvent], prefs: &CalendarPrefs, locale: Locale, now: i64) -> Vec<CalendarEvent> {
    let mut events = base.to_vec();
    if prefs.include_timed_todos && builtins::is_enabled(TODOS_PLUGIN_ID) {
        if let Some((_, data)) = crate::todos::for_sync() {
            let inputs: Vec<TodoInput<'_>> = data
                .todos
                .iter()
                .map(|item| TodoInput { id: item.id.as_str(), title: item.title.as_str(), completed: item.completed })
                .collect();
            let extra = todo_events(&inputs, now, todo_calendar_label(locale));
            if !extra.is_empty() {
                events.extend(extra);
                events.sort_by_key(|event| event.start_ms);
            }
        }
    }
    events
}

pub(crate) fn wake() {
    let mut state = lock();
    state.rung = true;
    drop(state);
    BELL.notify_one();
}

pub(crate) fn notify_sources_changed() {
    let mut state = lock();
    state.refresh_requested = true;
    state.rung = true;
    drop(state);
    BELL.notify_one();
}

pub(crate) fn on_snapshot_updated(snapshot: &CalendarSnapshot, sources: &[CalendarSource]) {
    let mut state = lock();
    state.snapshot = snapshot.clone();
    state.sources = sources.to_vec();
    state.last_refresh_at_ms = now_ms();
    state.rung = true;
    drop(state);
    BELL.notify_one();
}

fn join_meeting(link: String, pause_media: bool) {
    tauri::async_runtime::spawn_blocking(move || {
        if pause_media {
            crate::media_control::pause_if_playing();
        }
        if let Err(error) = tauri_plugin_opener::open_url(&link, None::<&str>) {
            eprintln!("failed to open calendar meeting link: {error}");
        }
    });
}

pub(crate) fn join_shortcut_pressed() {
    if !builtins::is_enabled(PLUGIN_ID) {
        return;
    }
    let settings = kernel::settings();
    let bg = settings.read::<BackgroundSettings>();
    let prefs = settings.read::<CalendarPrefs>().normalized();
    let remind_minutes = normalize_remind_minutes(bg.calendar_remind_minutes);
    let locale = kernel::locale();
    let now = now_ms();
    let base = lock().snapshot.events.clone();
    let events = combined_events(&base, &prefs, locale, now);
    if let Some(target) = resolve_join_target(true, &events, now, remind_minutes, &prefs) {
        join_meeting(target.link, target.pause_media);
    }
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    if action != ReminderAction::Complete {
        return;
    }
    if id.starts_with(HEALTH_REMINDER_PREFIX) {
        if let Err(error) = crate::settings_window::open_section(app, "calendar") {
            eprintln!("failed to open calendar settings: {error}");
        }
        return;
    }
    if id.starts_with(MEETING_REMINDER_PREFIX) {
        let link = lock().meeting_links.get(id).cloned();
        if let Some(link) = link {
            let prefs = kernel::settings().read::<CalendarPrefs>().normalized();
            join_meeting(link, prefs.pause_media_on_join);
        }
    }
}

fn run_loop(home: &Path) {
    let refresh_every_ms = REFRESH_AFTER.as_millis() as i64;
    loop {
        let enabled = builtins::is_enabled(PLUGIN_ID);
        let (need_refresh, was_cleared) = {
            let mut state = lock();
            state.rung = false;
            let now = now_ms();
            let due = state.refresh_requested
                || state.last_refresh_at_ms == 0
                || now.saturating_sub(state.last_refresh_at_ms) >= refresh_every_ms;
            if enabled && due {
                state.refresh_requested = false;
            }
            (enabled && due, state.cleared_when_disabled)
        };

        if enabled && need_refresh {
            match sources::read(home) {
                Ok(saved_sources) if saved_sources.is_empty() => {
                    let mut state = lock();
                    let had_events = !state.snapshot.events.is_empty() || !state.sources.is_empty();
                    state.snapshot = CalendarSnapshot::default();
                    state.sources.clear();
                    state.last_refresh_at_ms = now_ms();
                    drop(state);
                    if had_events {
                        kernel::send(Target::Everywhere, EVENTS_UPDATED_EVENT, serde_json::Value::Null);
                    }
                }
                Ok(saved_sources) => {
                    let fetched = tauri::async_runtime::block_on(sync::read_events(home, false));
                    let mut state = lock();
                    state.last_refresh_at_ms = now_ms();
                    if let Ok(snapshot) = fetched {
                        state.snapshot = snapshot;
                        state.sources = saved_sources;
                        drop(state);
                        kernel::send(Target::Everywhere, EVENTS_UPDATED_EVENT, serde_json::Value::Null);
                    }
                }
                Err(_) => {
                    lock().last_refresh_at_ms = now_ms();
                }
            }
        }

        let settings = kernel::settings();
        let bg = settings.read::<BackgroundSettings>();
        let prefs = settings.read::<CalendarPrefs>().normalized();
        let locale = kernel::locale();
        let now = now_ms();
        let local_now = Local::now();

        let (base_events, sources_clone, health_clone, next_refresh_at_ms) = {
            let state = lock();
            (
                state.snapshot.events.clone(),
                state.sources.clone(),
                state.snapshot.health.clone(),
                (state.last_refresh_at_ms > 0).then_some(state.last_refresh_at_ms + refresh_every_ms),
            )
        };
        let events = if enabled {
            combined_events(&base_events, &prefs, locale, now)
        } else {
            Vec::new()
        };

        let (eval, persisted_to_save) = {
            let mut state = lock();
            let Runtime { reminded_meetings, meeting_links, persisted, .. } = &mut *state;
            let ctx = EvalContext {
                enabled,
                events: &events,
                sources: &sources_clone,
                health: &health_clone,
                bg: &bg,
                prefs: &prefs,
                locale,
                now,
                local_now,
            };
            let eval = evaluate_state(&ctx, reminded_meetings, meeting_links, persisted);
            let to_save = eval.persisted_changed.then(|| persisted.clone());
            if enabled {
                state.cleared_when_disabled = false;
            } else {
                state.last_refresh_at_ms = 0;
                state.cleared_when_disabled = true;
            }
            (eval, to_save)
        };

        if eval.clear_all {
            if !was_cleared {
                outlet::replace_source("calendar", Vec::new());
                outlet::replace_source("calendar.health", Vec::new());
            }
        } else {
            for id in &eval.dismiss {
                outlet::act(id, ReminderAction::Dismiss);
            }
            for reminder in eval.push {
                outlet::push(reminder);
            }
        }
        if let Some(saved) = persisted_to_save {
            if let Err(error) = save_state(home, &saved) {
                eprintln!("could not save calendar background state: {error}");
            }
        }

        let wait_ms = if enabled {
            let wake_at = next_wakeup_ms(&events, now, &prefs, next_refresh_at_ms, local_now);
            (wake_at - now).clamp(MIN_SLEEP_MS as i64, MAX_SLEEP_MS as i64) as u64
        } else {
            MAX_SLEEP_MS
        };
        let state = lock();
        drop(BELL.wait_timeout_while(state, Duration::from_millis(wait_ms), |s| !s.rung).unwrap_or_else(PoisonError::into_inner));
    }
}

pub(crate) fn init(app: &AppHandle) {
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else {
        return;
    };
    let initial = load_state(&home, &kernel::settings());
    lock().persisted = initial;
    kernel::on_settings(|_, change| {
        if change.keys.contains(BackgroundSettings::KEY) || change.keys.contains(CALENDAR_PREFS_KEY) {
            wake();
        }
    });
    let spawned = std::thread::Builder::new().name("fuyu-calendar".into()).spawn(move || run_loop(&home));
    if let Err(error) = spawned {
        eprintln!("calendar background worker did not start: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_state_migrates_legacy_settings_keys_and_prefers_saved_file() {
        let dir = std::env::temp_dir().join(format!("fuyu-cal-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let raw_settings = serde_json::json!({
            "app": "fuyu",
            "version": 1,
            "keys": {
                "fuyu-calendar-eve-reminded": "\"2026-10-01\"",
                "fuyu-integration-health-dismissed": "{\"calendar:c1\":\"sig1\",\"mail:m1\":\"sig2\"}"
            }
        })
        .to_string();
        let settings = Settings::parse(&raw_settings);
        let migrated = load_state(&dir, &settings);
        assert_eq!(migrated.eve_reminded, "2026-10-01");
        assert_eq!(migrated.health_dismissed.get("calendar:c1").map(String::as_str), Some("sig1"));
        assert!(!migrated.health_dismissed.contains_key("mail:m1"));

        let updated = PersistedState {
            eve_reminded: "2026-10-02".into(),
            health_dismissed: BTreeMap::from([("calendar:c2".into(), "sig3".into())]),
        };
        save_state(&dir, &updated).unwrap();
        assert_eq!(load_state(&dir, &settings), updated);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evaluate_state_deduplicates_meetings_and_holiday_eve_and_clears_when_disabled() {
        let local_now = Local::now();
        let now = local_now.timestamp_millis();
        let event = CalendarEvent {
            uid: "m1".into(),
            title: "Standup".into(),
            start_ms: now + 60_000,
            end_ms: now + 1_860_000,
            all_day: false,
            location: None,
            meeting_link: Some("https://meet.google.com/abc-defg-hij".into()),
            calendar: "Work".into(),
            declined: false,
            free: false,
        };
        let bg = BackgroundSettings::default();
        let prefs = CalendarPrefs::default();
        let mut reminded = HashSet::new();
        let mut links = HashMap::new();
        let mut persisted = PersistedState::default();

        let empty_health = BTreeMap::new();
        let ctx1 = EvalContext { enabled: true, events: std::slice::from_ref(&event), sources: &[], health: &empty_health, bg: &bg, prefs: &prefs, locale: Locale::Chinese, now, local_now };
        let first = evaluate_state(&ctx1, &mut reminded, &mut links, &mut persisted);
        assert_eq!(first.push.len(), 1);
        assert!(links.contains_key(&first.push[0].id));

        let ctx2 = EvalContext { now: now + 10_000, ..ctx1 };
        let second = evaluate_state(&ctx2, &mut reminded, &mut links, &mut persisted);
        assert!(second.push.is_empty());

        let ctx3 = EvalContext { enabled: false, now: now + 20_000, ..ctx1 };
        let disabled = evaluate_state(&ctx3, &mut reminded, &mut links, &mut persisted);
        assert!(disabled.clear_all);
    }
}
