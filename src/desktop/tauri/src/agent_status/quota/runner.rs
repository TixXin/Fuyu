use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use chrono::Utc;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    kernel::{
        self,
        background::BackgroundSettings,
        outlet,
        reminders::ReminderAction,
        settings::Stored,
        Locale,
    },
    plugin_kernel::builtins,
};

use super::super::{
    harness, host, per_agent_hooks, read_agent_hooks_state_in, read_agent_status_in, session_scan,
    status_watch, PLUGIN_ID,
};
use super::{
    alerts::{
        normalize_window_subs, take_due_window_subs, EarlyResetState, QuotaAgent, QuotaState,
        QuotaWindowSub, ReminderTarget, DUE_GRACE_MS, OFFICIAL_RESET_REMINDER_PREFIX,
        QUOTA_REMINDER_SOURCE,
    },
    auto_hooks::{
        allows_auto_hooks, auto_hook_key, auto_hook_targets, format_auto_hook_reminder,
        should_keep_awake_for_agents, AutoHookOptions, AUTO_HOOK_REMINDER_PREFIX,
    },
    prefs::{
        AgentPushSettings, AgentSoundSettings, OfficialResetSettings, AGENT_PUSH_STORAGE_KEY,
        AGENT_SOUNDS_STORAGE_KEY, OFFICIAL_RESET_STORAGE_KEY,
    },
    runner_eval::{
        evaluate_due_window_subs, evaluate_official_reset_events, evaluate_usage_alerts,
        is_agent_reminder_id, load_quota_state, load_window_subs, resolve_reminder_action,
        save_quota_state, save_window_subs, AlertBatch, PersistedQuotaState, UsageEvalContext,
    },
    runner_io::{
        dispatch_pushes, execute_reminder_target, fetch_provider_usage, fetch_usage_snapshot,
        play_quota_sound,
    },
    tide::{
        empty_tide, load_tide, local_day_and_slot, record_tide, save_tide, TideDay,
        TideSessionInput,
    },
};

pub(crate) const AGENT_TIDE_UPDATED_EVENT: &str = "agent-tide-updated";
pub(crate) const QUOTA_RESET_SUBS_UPDATED_EVENT: &str = "quota-reset-subs-changed";
pub(crate) const OFFICIAL_RESET_FEED_UPDATED_EVENT: &str = "official-reset-feed-updated";

const USAGE_POLL_MS: i64 = 30_000;
const SUB_POLL_MS: i64 = 15_000;
const KEEP_AWAKE_TIDE_MS: i64 = 30_000;
const FIRST_HOOK_CHECK_MS: i64 = 20_000;
const HOOK_CHECK_EVERY_MS: i64 = 10 * 60_000;
const MIN_SLEEP_MS: u64 = 250;
const MAX_SLEEP_MS: u64 = 60_000;
const MAX_STORED_TARGETS: usize = 128;

struct Runtime {
    home: Option<PathBuf>,
    quota: QuotaState,
    early: EarlyResetState,
    persisted: PersistedQuotaState,
    subs: Vec<QuotaWindowSub>,
    tide: Option<TideDay>,
    tried_hooks: HashSet<String>,
    targets: HashMap<String, ReminderTarget>,
    booted_at_ms: i64,
    last_usage_ms: i64,
    last_sub_ms: i64,
    last_reset_feed_ms: i64,
    last_hook_ms: i64,
    last_tide_ms: i64,
    last_keep_awake: Option<(bool, bool)>,
    was_enabled: bool,
    rung: bool,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            home: None,
            quota: QuotaState::default(),
            early: EarlyResetState::default(),
            persisted: PersistedQuotaState::default(),
            subs: Vec::new(),
            tide: None,
            tried_hooks: HashSet::new(),
            targets: HashMap::new(),
            booted_at_ms: 0,
            last_usage_ms: 0,
            last_sub_ms: 0,
            last_reset_feed_ms: 0,
            last_hook_ms: 0,
            last_tide_ms: 0,
            last_keep_awake: None,
            was_enabled: true,
            rung: false,
        }
    }
}

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static BELL: Condvar = Condvar::new();
static STARTED: OnceLock<()> = OnceLock::new();

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

fn lock() -> MutexGuard<'static, Runtime> {
    runtime().lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub(crate) fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    if !is_agent_reminder_id(id) {
        return None;
    }
    if id.starts_with(AUTO_HOOK_REMINDER_PREFIX) {
        return Some(match locale {
            Locale::Chinese => "查看接入",
            Locale::English => "View setup",
        });
    }
    if id.starts_with(OFFICIAL_RESET_REMINDER_PREFIX) {
        let has_url = matches!(lock().targets.get(id), Some(ReminderTarget::Url(_)));
        if has_url {
            return Some(match locale {
                Locale::Chinese => "打开详情",
                Locale::English => "Open link",
            });
        }
    }
    Some(match locale {
        Locale::Chinese => "查看用量",
        Locale::English => "View usage",
    })
}

pub(crate) fn opens_on_body_click(id: &str) -> bool {
    is_agent_reminder_id(id)
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    let target = {
        let mut state = lock();
        resolve_reminder_action(&mut state.targets, id, action)
    };
    if let Some(target) = target {
        execute_reminder_target(app, target);
    }
}

fn remember_target(targets: &mut HashMap<String, ReminderTarget>, id: String, target: ReminderTarget) {
    if targets.len() >= MAX_STORED_TARGETS {
        targets.clear();
    }
    targets.insert(id, target);
}

fn deliver_batch(
    batch: AlertBatch,
    sound_settings: &AgentSoundSettings,
    push_settings: &AgentPushSettings,
) {
    if !batch.reminders.is_empty() {
        let mut state = lock();
        for (reminder, target) in &batch.reminders {
            remember_target(&mut state.targets, reminder.id.clone(), target.clone());
        }
        drop(state);
        for (reminder, _) in batch.reminders {
            outlet::push(reminder);
        }
    }
    if let Some(sound) = batch.sound {
        play_quota_sound(sound_settings, sound);
    }
    if !batch.pushes.is_empty() {
        dispatch_pushes(batch.pushes, push_settings.clone());
    }
}

fn sync_keep_awake_and_tide(
    app: &AppHandle,
    home_dir: &Path,
    fuyu_home: &Path,
    agent_dir: &Path,
    bg: &BackgroundSettings,
    enabled: bool,
    now: i64,
) {
    let sessions = if enabled {
        host::local_and_remote(home_dir, fuyu_home, agent_dir, session_scan::ACTIVE_WINDOW_MS)
    } else {
        Vec::new()
    };
    let status_snapshot = if enabled { Some(read_agent_status_in(agent_dir)) } else { None };
    let other_phases: Vec<&str> = status_snapshot
        .as_ref()
        .map(|snap| snap.others.iter().map(|entry| entry.phase.as_str()).collect())
        .unwrap_or_default();
    let phases = sessions
        .iter()
        .map(|session| session.phase)
        .chain(other_phases.iter().copied());
    let approval_pending = enabled && crate::agent_approval::has_pending();
    let keep_awake_active = should_keep_awake_for_agents(phases, enabled && bg.agent_keep_awake, approval_pending);
    let keep_display = bg.agent_keep_awake_display;

    let should_apply_awake = {
        let mut state = lock();
        if state.last_keep_awake != Some((keep_awake_active, keep_display)) {
            state.last_keep_awake = Some((keep_awake_active, keep_display));
            true
        } else {
            false
        }
    };
    if should_apply_awake {
        if let Err(error) = crate::system::keep_awake::set_keep_awake_policy(keep_awake_active, keep_display) {
            eprintln!("failed to update agent keep-awake policy: {error}");
        }
    }

    if enabled {
        let tide_inputs: Vec<TideSessionInput<'_>> = sessions
            .iter()
            .map(|session| TideSessionInput {
                provider: session.provider,
                session_id: session.session_id.as_str(),
                phase: session.phase,
            })
            .collect();
        let updated = {
            let mut state = lock();
            let (today, _) = local_day_and_slot(now);
            state.last_tide_ms = now;
            let current = state.tide.get_or_insert_with(|| load_tide(fuyu_home, &today));
            let (next, changed) = record_tide(current, &tide_inputs, now);
            if changed {
                *current = next.clone();
                Some(next)
            } else {
                None
            }
        };
        if let Some(tide) = updated {
            if let Err(error) = save_tide(fuyu_home, &tide) {
                eprintln!("failed to save agent tide: {error}");
            }
            let _ = app.emit(AGENT_TIDE_UPDATED_EVENT, &tide);
        }
    }
}

fn check_auto_hooks(home_dir: &Path, agent_dir: &Path, bg: &BackgroundSettings, locale: Locale) {
    if !bg.agent_hooks_auto_install && !bg.agent_hooks_auto_update {
        return;
    }
    let allow_auto = allows_auto_hooks(cfg!(debug_assertions), Some(crate::home_dir::source()))
        && crate::dev_lane::lane().is_none();
    if !allow_auto {
        return;
    }
    let before = read_agent_hooks_state_in(agent_dir, home_dir);
    let providers: Vec<&str> = harness::with_hooks().map(|(id, _)| id).collect();
    let targets = {
        let mut state = lock();
        let targets = auto_hook_targets(
            &before,
            &providers,
            &bg.agent_hidden_providers,
            AutoHookOptions {
                install: bg.agent_hooks_auto_install,
                update: bg.agent_hooks_auto_update,
            },
            &state.tried_hooks,
        );
        for provider in &targets {
            state.tried_hooks.insert(auto_hook_key(&before, provider));
        }
        targets
    };
    if targets.is_empty() {
        return;
    }
    if let Err(error) = per_agent_hooks::install_in_with_mode(agent_dir, home_dir, &targets, true, allow_auto) {
        eprintln!("failed to auto-install agent hooks: {error}");
        return;
    }
    let after = read_agent_hooks_state_in(agent_dir, home_dir);
    if let Some(reminder) = format_auto_hook_reminder(&before, &after, &targets, locale) {
        let mut state = lock();
        remember_target(&mut state.targets, reminder.id.clone(), ReminderTarget::AgentConnectSettings);
        drop(state);
        outlet::push(reminder);
    }
}

fn next_wait_ms(
    now: i64,
    enabled: bool,
    reset_enabled: bool,
    reset_interval_ms: i64,
    has_subs: bool,
    auto_hooks_on: bool,
    state: &Runtime,
) -> Option<Duration> {
    if !enabled {
        return None;
    }
    let mut deadlines: Vec<i64> = vec![
        state.last_tide_ms.saturating_add(KEEP_AWAKE_TIDE_MS),
        state.last_usage_ms.saturating_add(USAGE_POLL_MS),
    ];
    if has_subs {
        deadlines.push(state.last_sub_ms.saturating_add(SUB_POLL_MS));
    }
    if reset_enabled {
        deadlines.push(state.last_reset_feed_ms.saturating_add(reset_interval_ms));
    }
    if auto_hooks_on {
        let hook_due = if state.last_hook_ms == 0 {
            state.booted_at_ms.saturating_add(FIRST_HOOK_CHECK_MS)
        } else {
            state.last_hook_ms.saturating_add(HOOK_CHECK_EVERY_MS)
        };
        deadlines.push(hook_due);
    }
    let earliest = deadlines.into_iter().min()?;
    let wait = (earliest - now).clamp(MIN_SLEEP_MS as i64, MAX_SLEEP_MS as i64) as u64;
    Some(Duration::from_millis(wait))
}

fn run_loop(app: &AppHandle, fuyu_home: &Path, agent_dir: &Path) {
    loop {
        let now = now_ms();
        let enabled = builtins::is_enabled(PLUGIN_ID);
        let settings = kernel::settings();
        let bg = settings.read::<BackgroundSettings>();
        let reset_settings = OfficialResetSettings::from_raw(settings.text(OFFICIAL_RESET_STORAGE_KEY));
        let sound_settings = AgentSoundSettings::from_raw(settings.text(AGENT_SOUNDS_STORAGE_KEY));
        let push_settings = AgentPushSettings::from_raw(settings.text(AGENT_PUSH_STORAGE_KEY));
        let locale = kernel::locale();
        let reset_interval_ms = i64::from(reset_settings.interval_minutes.max(5)) * 60_000;
        let auto_hooks_on = bg.agent_hooks_auto_install || bg.agent_hooks_auto_update;

        let (need_usage, need_subs, need_reset_feed, need_hooks, was_enabled) = {
            let mut state = lock();
            state.rung = false;
            let was = state.was_enabled;
            state.was_enabled = enabled;
            let need_usage = enabled && (state.last_usage_ms == 0 || now - state.last_usage_ms >= USAGE_POLL_MS);
            let need_subs = enabled && !state.subs.is_empty() && (state.last_sub_ms == 0 || now - state.last_sub_ms >= SUB_POLL_MS);
            let need_reset_feed = enabled
                && reset_settings.enabled
                && (state.last_reset_feed_ms == 0 || now - state.last_reset_feed_ms >= reset_interval_ms);
            let need_hooks = enabled
                && auto_hooks_on
                && if state.last_hook_ms == 0 {
                    now - state.booted_at_ms >= FIRST_HOOK_CHECK_MS
                } else {
                    now - state.last_hook_ms >= HOOK_CHECK_EVERY_MS
                };
            (need_usage, need_subs, need_reset_feed, need_hooks, was)
        };

        if !enabled {
            if was_enabled {
                outlet::replace_source(QUOTA_REMINDER_SOURCE, Vec::new());
                let mut state = lock();
                let need_release = state.last_keep_awake.is_some_and(|(active, _)| active);
                state.last_keep_awake = Some((false, bg.agent_keep_awake_display));
                drop(state);
                if need_release {
                    let _ = crate::system::keep_awake::set_keep_awake_policy(false, bg.agent_keep_awake_display);
                }
            }
            let guard = lock();
            if !guard.rung {
                drop(BELL.wait(guard).unwrap_or_else(PoisonError::into_inner));
            }
            continue;
        }

        if let Ok(home_dir) = crate::system::windows_home_dir() {
            sync_keep_awake_and_tide(app, &home_dir, fuyu_home, agent_dir, &bg, enabled, now);

            if need_usage {
                let with_cost = bg.agent_cost_budget_daily > 0.0 || bg.agent_cost_budget_weekly > 0.0;
                let snapshot = tauri::async_runtime::block_on(fetch_usage_snapshot(
                    &home_dir,
                    fuyu_home,
                    agent_dir,
                    &bg.agent_hidden_providers,
                    with_cost,
                    reset_settings.codex_official_usage,
                    now,
                ));
                let (batch, persisted_to_save) = {
                    let mut state = lock();
                    state.last_usage_ms = now_ms();
                    let Runtime { quota, early, persisted, .. } = &mut *state;
                    let eval_ctx = UsageEvalContext {
                        bg: &bg,
                        reset_settings: &reset_settings,
                        push_settings: &push_settings,
                        locale,
                    };
                    let batch = evaluate_usage_alerts(quota, early, persisted, &snapshot, &eval_ctx);
                    let to_save = batch.persisted_changed.then(|| state.persisted.clone());
                    (batch, to_save)
                };
                if let Some(persisted) = persisted_to_save {
                    if let Err(error) = save_quota_state(fuyu_home, &persisted) {
                        eprintln!("failed to save agent quota state: {error}");
                    }
                }
                deliver_batch(batch, &sound_settings, &push_settings);
            }

            if need_subs {
                let due_and_rem = {
                    let mut state = lock();
                    state.last_sub_ms = now_ms();
                    let (due, remaining) = take_due_window_subs(&state.subs, state.last_sub_ms, DUE_GRACE_MS);
                    let changed = !due.is_empty() || remaining.len() != state.subs.len();
                    if changed {
                        state.subs = remaining.clone();
                    }
                    changed.then_some((due, remaining))
                };
                if let Some((due, remaining)) = due_and_rem {
                    if let Err(error) = save_window_subs(fuyu_home, &remaining) {
                        eprintln!("failed to save window reset subs: {error}");
                    }
                    let _ = app.emit(QUOTA_RESET_SUBS_UPDATED_EVENT, &remaining);
                    if !due.is_empty() {
                        let providers: HashSet<QuotaAgent> = due.iter().map(|item| item.agent).collect();
                        let fetched = tauri::async_runtime::block_on(async {
                            let mut map = HashMap::new();
                            for agent in providers {
                                let usage = fetch_provider_usage(
                                    agent,
                                    &home_dir,
                                    agent_dir,
                                    reset_settings.codex_official_usage,
                                )
                                .await;
                                map.insert(agent, usage);
                            }
                            map
                        });
                        let batch = evaluate_due_window_subs(
                            &due,
                            &fetched,
                            &reset_settings,
                            &push_settings,
                            locale,
                            now_ms(),
                        );
                        deliver_batch(batch, &sound_settings, &push_settings);
                    }
                }
            }

            if need_reset_feed {
                lock().last_reset_feed_ms = now_ms();
                if let Ok(result) = tauri::async_runtime::block_on(crate::reset_feed::check_in_background(fuyu_home)) {
                    let _ = app.emit(OFFICIAL_RESET_FEED_UPDATED_EVENT, &result.snapshot);
                    let batch = evaluate_official_reset_events(
                        &result.fresh_events,
                        &reset_settings,
                        &bg.agent_hidden_providers,
                        &push_settings,
                        locale,
                        now_ms(),
                    );
                    deliver_batch(batch, &sound_settings, &push_settings);
                }
            }

            if need_hooks {
                lock().last_hook_ms = now_ms();
                check_auto_hooks(&home_dir, agent_dir, &bg, locale);
            }
        }

        let guard = lock();
        if guard.rung {
            continue;
        }
        let has_subs = !guard.subs.is_empty();
        let wait = next_wait_ms(
            now_ms(),
            enabled,
            reset_settings.enabled,
            reset_interval_ms,
            has_subs,
            auto_hooks_on,
            &guard,
        );
        match wait {
            Some(duration) => drop(BELL.wait_timeout_while(guard, duration, |state| !state.rung).unwrap_or_else(PoisonError::into_inner)),
            None => drop(BELL.wait_while(guard, |state| !state.rung).unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

pub(crate) fn wake() {
    let mut state = lock();
    state.rung = true;
    drop(state);
    BELL.notify_one();
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    if keys.contains(BackgroundSettings::KEY)
        || keys.contains(OFFICIAL_RESET_STORAGE_KEY)
        || keys.contains(AGENT_SOUNDS_STORAGE_KEY)
        || keys.contains(AGENT_PUSH_STORAGE_KEY)
    {
        wake();
    }
}

pub(crate) fn init(app: &AppHandle) {
    let mut should_spawn = false;
    STARTED.get_or_init(|| {
        should_spawn = true;
    });
    if !should_spawn {
        wake();
        return;
    }
    let Ok(fuyu_home) = crate::home_dir::fuyu_home(app.path()) else { return };
    let agent_dir = crate::home_dir::agent_home(app.path()).unwrap_or_else(|_| fuyu_home.clone());
    let now = now_ms();
    let (today, _) = local_day_and_slot(now);
    {
        let mut state = lock();
        state.home = Some(fuyu_home.clone());
        state.booted_at_ms = now;
        state.persisted = load_quota_state(&fuyu_home);
        state.subs = load_window_subs(&fuyu_home);
        state.tide = Some(load_tide(&fuyu_home, &today));
    }
    status_watch::ensure_started(app);
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("fuyu-agent-background".into())
        .spawn(move || run_loop(&handle, &fuyu_home, &agent_dir));
    if let Err(error) = spawned {
        eprintln!("agent background runner could not start: {error}");
    }
}

#[tauri::command]
pub async fn get_agent_tide(app: AppHandle) -> Result<TideDay, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let (today, _) = local_day_and_slot(now_ms());
    let mut state = lock();
    let tide = state.tide.get_or_insert_with(|| load_tide(&home, &today));
    if tide.day != today {
        *tide = empty_tide(&today);
    }
    Ok(tide.clone())
}

#[tauri::command]
pub async fn get_quota_reset_subs(app: AppHandle) -> Result<Vec<QuotaWindowSub>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let mut state = lock();
    if state.home.is_none() {
        state.subs = load_window_subs(&home);
        state.home = Some(home);
    }
    Ok(state.subs.clone())
}

#[tauri::command]
pub async fn set_quota_reset_subs(
    app: AppHandle,
    subs: Vec<QuotaWindowSub>,
) -> Result<Vec<QuotaWindowSub>, String> {
    let home = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let normalized = normalize_window_subs(subs);
    save_window_subs(&home, &normalized)?;
    {
        let mut state = lock();
        state.home = Some(home);
        state.subs = normalized.clone();
        state.rung = true;
    }
    BELL.notify_one();
    let _ = app.emit(QUOTA_RESET_SUBS_UPDATED_EVENT, &json!(normalized));
    Ok(normalized)
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
