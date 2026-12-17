use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use chrono::Utc;

use crate::{
    background::BackgroundSettings,
    builtins,
    locale::Locale,
    outlet,
    reminders::ReminderAction,
    reset_feed::{self, client, ResetFeedCheckResult},
    settings::{self, Stored},
    shell_hooks,
    system::keep_awake_service,
};

use super::super::{
    env::windows_home_dir, harness, per_agent_hooks, read_agent_hooks_state_in, read_agent_status_in,
    scan_hub, session_scan,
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
    runner_io::{dispatch_pushes, fetch_provider_usage, fetch_usage_snapshot, play_quota_sound},
    tide::{
        empty_tide, load_tide, local_day_and_slot, record_tide, save_tide, TideDay,
        TideSessionInput,
    },
};

pub const AGENT_TIDE_UPDATED_EVENT: &str = "agent-tide-updated";
pub const QUOTA_RESET_SUBS_UPDATED_EVENT: &str = "quota-reset-subs-changed";
pub const OFFICIAL_RESET_FEED_UPDATED_EVENT: &str = "official-reset-feed-updated";

const USAGE_POLL_MS: i64 = 30_000;
const SUB_POLL_MS: i64 = 15_000;
const KEEP_AWAKE_TIDE_MS: i64 = 30_000;
const SCAN_MAX_AGE_MS: i64 = 20_000;
const FIRST_HOOK_CHECK_MS: i64 = 20_000;
const HOOK_CHECK_EVERY_MS: i64 = 10 * 60_000;
const MIN_SLEEP_MS: u64 = 250;
const MAX_SLEEP_MS: u64 = 60_000;
const MAX_STORED_TARGETS: usize = 128;

#[derive(Default)]
struct Runtime {
    home: Option<PathBuf>,
    agent_dir: Option<PathBuf>,
    loaded: bool,
    desired: bool,
    running: bool,
    generation: u64,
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

static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static BELL: Condvar = Condvar::new();

struct RunningGuard {
    generation: u64,
    armed: bool,
}

impl RunningGuard {
    fn new(generation: u64) -> Self {
        Self { generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = lock();
        if state.generation == self.generation {
            state.running = false;
            BELL.notify_all();
        }
    }
}

fn runtime() -> &'static Mutex<Runtime> {
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
}

fn lock() -> MutexGuard<'static, Runtime> {
    runtime().lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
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

pub fn opens_on_body_click(id: &str) -> bool {
    is_agent_reminder_id(id)
}

pub fn take_reminder_target(id: &str, action: ReminderAction) -> Option<ReminderTarget> {
    let mut state = lock();
    resolve_reminder_action(&mut state.targets, id, action)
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
    home_dir: &Path,
    fuyu_home: &Path,
    agent_dir: &Path,
    bg: &BackgroundSettings,
    enabled: bool,
    now: i64,
) {
    let sessions = if enabled {
        let window_ms = (i64::from(bg.agent_session_hours.clamp(1, 24)) * 60 * 60_000).max(session_scan::ACTIVE_WINDOW_MS);
        let scanned = scan_hub::read(home_dir, fuyu_home, agent_dir, window_ms, SCAN_MAX_AGE_MS).scanned;
        scanned
            .raw
            .iter()
            .filter(|session| scanned.at - session.updated_at <= session_scan::ACTIVE_WINDOW_MS)
            .cloned()
            .collect()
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
        if let Err(error) = keep_awake_service::global().set_agent_policy(keep_awake_active, keep_display) {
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
            settings::send_everywhere(AGENT_TIDE_UPDATED_EVENT, &tide);
        }
    }
}

async fn check_reset_feed(home: &Path) -> Result<ResetFeedCheckResult, String> {
    let build_client = || client::build(&builtins::config("claude-usage"), shell_hooks::current());
    reset_feed::check_in_home(home.to_path_buf(), false, build_client).await
}

fn check_auto_hooks(home_dir: &Path, agent_dir: &Path, bg: &BackgroundSettings, locale: Locale) {
    if !bg.agent_hooks_auto_install && !bg.agent_hooks_auto_update {
        return;
    }
    let allow_auto = allows_auto_hooks(cfg!(debug_assertions), Some(fuyu_base::home_dir::source()))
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

fn clear_disabled_effects(keep_display: bool) {
    outlet::replace_source(QUOTA_REMINDER_SOURCE, Vec::new());
    let need_release = {
        let mut state = lock();
        let release = state.last_keep_awake.is_some_and(|(active, _)| active);
        state.last_keep_awake = Some((false, keep_display));
        release
    };
    if need_release {
        let _ = keep_awake_service::global().set_agent_policy(false, keep_display);
    }
}

fn spawn_locked(mut state: MutexGuard<'static, Runtime>) {
    if !state.desired || state.running {
        drop(state);
        BELL.notify_all();
        return;
    }
    let (Some(fuyu_home), Some(agent_dir)) = (state.home.clone(), state.agent_dir.clone()) else {
        drop(state);
        return;
    };
    if !state.loaded {
        let now = now_ms();
        let (today, _) = local_day_and_slot(now);
        state.booted_at_ms = now;
        state.persisted = load_quota_state(&fuyu_home);
        state.subs = load_window_subs(&fuyu_home);
        state.tide = Some(load_tide(&fuyu_home, &today));
        state.loaded = true;
    }
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    state.running = true;
    drop(state);
    let spawned = std::thread::Builder::new()
        .name("fuyu-agent-background".into())
        .spawn(move || run_loop(&fuyu_home, &agent_dir, generation));
    if let Err(error) = spawned {
        let mut state = lock();
        if state.generation == generation {
            state.running = false;
        }
        drop(state);
        BELL.notify_all();
        eprintln!("agent background runner could not start: {error}");
    }
}

fn run_loop(fuyu_home: &Path, agent_dir: &Path, generation: u64) {
    let mut run_guard = RunningGuard::new(generation);
    loop {
        let now = now_ms();
        let saved = settings::try_global().map(|hub| hub.settings()).unwrap_or_default();
        let bg = saved.read::<BackgroundSettings>();
        let reset_settings = OfficialResetSettings::from_raw(saved.text(OFFICIAL_RESET_STORAGE_KEY));
        let sound_settings = AgentSoundSettings::from_raw(saved.text(AGENT_SOUNDS_STORAGE_KEY));
        let push_settings = AgentPushSettings::from_raw(saved.text(AGENT_PUSH_STORAGE_KEY));
        let locale = settings::try_global().map(|hub| hub.locale()).unwrap_or_default();
        let reset_interval_ms = i64::from(reset_settings.interval_minutes.max(5)) * 60_000;
        let auto_hooks_on = bg.agent_hooks_auto_install || bg.agent_hooks_auto_update;

        let (enabled, need_usage, need_subs, need_reset_feed, need_hooks, was_enabled) = {
            let mut state = lock();
            state.rung = false;
            let enabled = state.desired;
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
            (enabled, need_usage, need_subs, need_reset_feed, need_hooks, was)
        };

        if !enabled {
            if was_enabled {
                clear_disabled_effects(bg.agent_keep_awake_display);
            }
            let mut state = lock();
            if state.desired {
                continue;
            }
            if state.generation == generation {
                state.running = false;
            }
            run_guard.disarm();
            drop(state);
            BELL.notify_all();
            return;
        }

        if let Ok(home_dir) = windows_home_dir() {
            sync_keep_awake_and_tide(&home_dir, fuyu_home, agent_dir, &bg, enabled, now);

            if need_usage {
                let with_cost = bg.agent_cost_budget_daily > 0.0 || bg.agent_cost_budget_weekly > 0.0;
                let snapshot = crate::claude_usage::block_on(fetch_usage_snapshot(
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
                    settings::send_everywhere(QUOTA_RESET_SUBS_UPDATED_EVENT, &remaining);
                    if !due.is_empty() {
                        let providers: HashSet<QuotaAgent> = due.iter().map(|item| item.agent).collect();
                        let fetched = crate::claude_usage::block_on(async {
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
                if let Ok(result) = crate::claude_usage::block_on(check_reset_feed(fuyu_home)) {
                    settings::send_everywhere(OFFICIAL_RESET_FEED_UPDATED_EVENT, &result.snapshot);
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
        if guard.rung || !guard.desired {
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
            Some(duration) => drop(BELL.wait_timeout_while(guard, duration, |state| !state.rung && state.desired).unwrap_or_else(PoisonError::into_inner)),
            None => drop(BELL.wait_while(guard, |state| !state.rung && state.desired).unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

pub fn wake() {
    let mut state = lock();
    state.rung = true;
    drop(state);
    BELL.notify_all();
}

pub fn start() {
    let mut state = lock();
    state.desired = true;
    state.rung = true;
    spawn_locked(state);
}

pub fn stop() {
    let (running, was_enabled) = {
        let mut state = lock();
        state.desired = false;
        state.rung = true;
        let running = state.running;
        let was_enabled = if running {
            state.was_enabled
        } else {
            std::mem::replace(&mut state.was_enabled, false)
        };
        (running, was_enabled)
    };
    BELL.notify_all();
    if !running && was_enabled {
        let keep_display = settings::try_global()
            .map(|hub| hub.settings().read::<BackgroundSettings>().agent_keep_awake_display)
            .unwrap_or(false);
        clear_disabled_effects(keep_display);
    }
}

pub fn is_running() -> bool {
    lock().running
}

pub fn settings_changed(keys: &BTreeSet<&'static str>) {
    if keys.contains(BackgroundSettings::KEY)
        || keys.contains(OFFICIAL_RESET_STORAGE_KEY)
        || keys.contains(AGENT_SOUNDS_STORAGE_KEY)
        || keys.contains(AGENT_PUSH_STORAGE_KEY)
    {
        wake();
    }
}

pub fn init(fuyu_home: PathBuf, agent_dir: PathBuf) {
    let mut state = lock();
    state.home = Some(fuyu_home);
    state.agent_dir = Some(agent_dir);
    spawn_locked(state);
}

pub fn today_tide(home: &Path) -> TideDay {
    let (today, _) = local_day_and_slot(now_ms());
    let mut state = lock();
    let tide = state.tide.get_or_insert_with(|| load_tide(home, &today));
    if tide.day != today {
        *tide = empty_tide(&today);
    }
    tide.clone()
}

pub fn window_subs(home: &Path) -> Vec<QuotaWindowSub> {
    let mut state = lock();
    if state.home.is_none() {
        state.subs = load_window_subs(home);
        state.home = Some(home.to_path_buf());
    }
    state.subs.clone()
}

pub fn set_window_subs(home: &Path, subs: Vec<QuotaWindowSub>) -> Result<Vec<QuotaWindowSub>, String> {
    let normalized = normalize_window_subs(subs);
    save_window_subs(home, &normalized)?;
    {
        let mut state = lock();
        state.home = Some(home.to_path_buf());
        state.subs = normalized.clone();
        state.rung = true;
    }
    BELL.notify_one();
    Ok(normalized)
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
