mod push;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use chrono::{Local, Timelike};
use serde_json::json;
use tauri::{AppHandle, Manager};

use crate::{
    island::entry::{self, Reveal},
    kernel::{
        self,
        background::BackgroundSettings,
        outlet,
        reminders::ReminderAction,
        settings::{Stored, AGENT_SESSION_FILTERS_KEY},
        Locale,
    },
    plugin_kernel::sound_service,
};

use super::{
    approval_hotkeys, external, focus, host,
    quota::{self, is_away, AgentPushSettings, AgentSoundSettings, AGENT_PUSH_STORAGE_KEY, AGENT_SOUNDS_STORAGE_KEY},
    sessions::AgentSessionSummary,
    snapshot::current_unix_millis,
};
use fuyu_kernel::agent_status::notices::{
    attention::{Attention, SeenTurns},
    detect::{session_key, AlertKinds},
    filters::SessionFilter,
    sounds, toast,
    watch::{Prefs, Scene, Step, Watch},
};

use fuyu_kernel::system::agent_notifications::OPENED_EVENT;
use fuyu_kernel::system::power_mode::{self, PowerMode, PowerRuntimeState};

const ALERTS_EVENT: &str = "agent-alerts";
const SEEN_EVENT: &str = "agent-seen-turns-changed";
const BUSY_MS: i64 = 1000;
const SAVER_BUSY_MS: i64 = 3000;
const IDLE_MS: i64 = 3000;
const RESTING_MS: i64 = 10_000;
const RESTS_AFTER_MS: i64 = 5 * 60_000;
const FRONT_MS: i64 = 2000;
const FED_FOR_MS: i64 = 5000;
const SHORTEST_MS: i64 = 100;

struct Desk {
    app: Option<AppHandle>,
    home: Option<PathBuf>,
    agent_dir: Option<PathBuf>,
    desired: bool,
    running: bool,
    generation: u64,
    attention: Attention,
    fed: Option<(Vec<AgentSessionSummary>, i64)>,
    window_ms: i64,
    rescan: bool,
    rung: bool,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    app: None,
    home: None,
    agent_dir: None,
    desired: false,
    running: false,
    generation: 0,
    attention: Attention::new(0),
    fed: None,
    window_ms: 0,
    rescan: false,
    rung: false,
});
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
        let mut desk = desk();
        if desk.generation == self.generation {
            desk.running = false;
            BELL.notify_all();
        }
    }
}

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ring(mut desk: MutexGuard<'static, Desk>) {
    desk.rung = true;
    drop(desk);
    BELL.notify_all();
}

fn spawn_locked(mut state: MutexGuard<'static, Desk>) {
    if !state.desired || state.running {
        drop(state);
        BELL.notify_all();
        return;
    }
    let (Some(app), Some(home), Some(agent_dir)) = (state.app.clone(), state.home.clone(), state.agent_dir.clone()) else {
        drop(state);
        return;
    };
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    state.running = true;
    drop(state);
    let spawned = std::thread::Builder::new()
        .name("fuyu-agent-notices".into())
        .spawn(move || run(&app, &home, &agent_dir, generation));
    if let Err(error) = spawned {
        let mut state = desk();
        if state.generation == generation {
            state.running = false;
        }
        drop(state);
        BELL.notify_all();
        eprintln!("agent session notices could not start: {error}");
    }
}

pub(crate) fn start_workers() {
    quota::start();
    fuyu_kernel::agent_status::status_watch::start();
    let mut desk = desk();
    desk.desired = true;
    desk.rung = true;
    spawn_locked(desk);
}

pub(crate) fn stop_workers() {
    quota::stop();
    fuyu_kernel::agent_status::status_watch::stop();
    let mut desk = desk();
    desk.desired = false;
    desk.rung = true;
    drop(desk);
    BELL.notify_all();
}

pub(crate) fn workers_running() -> bool {
    quota::is_running() || desk().running || fuyu_kernel::agent_status::status_watch::is_running()
}

pub(super) fn wake() {
    let mut desk = desk();
    desk.rescan = true;
    ring(desk);
}

pub(super) fn feed(sessions: &[AgentSessionSummary], window_ms: i64) {
    let mut desk = desk();
    if desk.window_ms != window_ms {
        return;
    }
    desk.fed = Some((sessions.to_vec(), current_unix_millis()));
    ring(desk);
}

pub(crate) fn wake_runner() {
    quota::wake();
    wake();
}

pub(crate) fn settings_changed(keys: &BTreeSet<&'static str>) {
    quota::settings_changed(keys);
    if [BackgroundSettings::KEY, AGENT_SOUNDS_STORAGE_KEY, AGENT_PUSH_STORAGE_KEY, AGENT_SESSION_FILTERS_KEY].iter().any(|key| keys.contains(key)) {
        ring(desk());
    }
}

pub(crate) fn reminder_action_label(id: &str, locale: Locale) -> Option<&'static str> {
    toast::key_of_reminder(id).map(|_| toast::open_label(locale)).or_else(|| quota::reminder_action_label(id, locale))
}

pub(crate) fn opens_on_body_click(id: &str) -> bool {
    toast::key_of_reminder(id).is_some() || quota::opens_on_body_click(id)
}

pub(crate) fn handle_reminder_action(app: &AppHandle, id: &str, action: ReminderAction) {
    match toast::key_of_reminder(id) {
        Some(key) if action == ReminderAction::Complete => open_session(app, key.to_owned()),
        Some(_) => {}
        None => quota::handle_reminder_action(app, id, action),
    }
}

fn open_session(app: &AppHandle, key: String) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let found = known_sessions().into_iter().find(|session| session_key(session) == key).is_some_and(|session| {
            let agent_dir = crate::home_dir::agent_home(app.path()).ok();
            let session_id = if session.remote_host.is_some() { "" } else { session.session_id.as_str() };
            focus::focus_session(agent_dir.as_deref(), session.provider, session.cwd.as_deref(), session.title.as_deref(), Some(session_id)).found
        });
        if !found {
            let _ = entry::open(&app, Reveal::Show, OPENED_EVENT, key);
        }
    });
}

static LAST_LIST: Mutex<Vec<AgentSessionSummary>> = Mutex::new(Vec::new());

fn known_sessions() -> Vec<AgentSessionSummary> {
    LAST_LIST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn shown_sessions(mut sessions: Vec<AgentSessionSummary>, hidden_providers: &[String], filters: &[SessionFilter], attention: &Attention) -> Vec<AgentSessionSummary> {
    let reported = external::remote_sessions();
    if !reported.is_empty() {
        sessions.extend(reported);
        sessions.sort_by_key(|session| (!matches!(session.phase, "running" | "waiting"), -session.updated_at));
    }
    sessions.retain(|session| {
        !hidden_providers.iter().any(|provider| provider == session.provider) && !filters.iter().any(|filter| filter.hides(session)) && !attention.is_hidden(session)
    });
    sessions
}

fn prefs(settings: &kernel::settings::Settings, background: &BackgroundSettings) -> Prefs {
    Prefs {
        kinds: AlertKinds {
            started: background.agent_alert_started,
            completed: background.agent_alert_completed,
            failed: background.agent_alert_failed,
            approval: background.agent_alert_approval,
            question: background.agent_alert_question,
        },
        remind_after_ms: i64::from(background.agent_remind_seconds) * 1000,
        sounds: AgentSoundSettings::from_raw(settings.text(AGENT_SOUNDS_STORAGE_KEY)),
        push: AgentPushSettings::from_raw(settings.text(AGENT_PUSH_STORAGE_KEY)),
        locale: kernel::locale(),
    }
}

fn sessions_in_front(agent_dir: &Path, sessions: &[AgentSessionSummary], targets: &[&AgentSessionSummary]) -> Vec<String> {
    let open = sessions.iter().filter(|session| !session.closed && session.remote_host.is_none());
    let mut refs: Vec<focus::SessionRef> = Vec::new();
    for session in targets.iter().copied().chain(open) {
        if !session.session_id.is_empty() && !refs.iter().any(|known| known.session_id == session.session_id) {
            refs.push(focus::SessionRef { provider: session.provider.to_owned(), session_id: session.session_id.clone() });
        }
    }
    focus::sessions_in_front(Some(agent_dir), &refs)
}

fn play(event: sounds::SoundEvent, settings: &AgentSoundSettings) {
    let now = Local::now();
    if !settings.audible(event.name(), now.hour() * 60 + now.minute()) {
        return;
    }
    let volume = settings.volume as f32 / 100.0;
    let played = sound_service::play_with(
        crate::home_dir::current(),
        event.name(),
        Some(&settings.pack),
        Some(volume),
        false,
        crate::platform::sound::play_file,
        crate::platform::sound::play_bytes,
    );
    if let Err(error) = played {
        eprintln!("could not play the {} sound: {}", event.name(), error.message);
    }
}

fn save(desk: &Desk) {
    if let Some(Err(error)) = desk.home.as_deref().map(|home| desk.attention.save(home)) {
        eprintln!("could not remember which agent sessions were looked at: {error}");
    }
}

fn tell_seen(app: &AppHandle, turns: &SeenTurns) {
    let _ = entry::tell(app, SEEN_EVENT, turns);
}

fn carry_out(app: &AppHandle, step: Step, prefs: &Prefs) {
    if !step.seen.is_empty() {
        let mut desk = desk();
        for session in &step.seen {
            desk.attention.mark_session(session);
        }
        save(&desk);
        let turns = desk.attention.seen_turns();
        drop(desk);
        tell_seen(app, &turns);
    }
    if !step.alerts.is_empty() && entry::is_open(app) {
        let _ = entry::open(app, Reveal::AsIs, ALERTS_EVENT, json!({ "alerts": step.alerts }));
    }
    for id in &step.withdrawn {
        outlet::act(id, ReminderAction::Dismiss);
    }
    for reminder in step.toasts {
        outlet::push(reminder);
    }
    for event in step.sounds.into_iter().chain(step.reminder_sounds) {
        play(event, &prefs.sounds);
    }
    push::send(step.pushes, prefs.push.clone(), prefs.locale);
}

fn page_reads(island_open: bool, fed_at: i64, now: i64) -> bool {
    island_open && now - fed_at < FED_FOR_MS
}

fn busy_interval_ms(power: PowerRuntimeState) -> i64 {
    match (power.mode, power.active) {
        (PowerMode::Saver, false) => SAVER_BUSY_MS,
        _ => BUSY_MS,
    }
}

fn run(app: &AppHandle, home: &Path, agent_dir: &Path, generation: u64) {
    let mut run_guard = RunningGuard::new(generation);
    let _power_wake = power_mode::on_change(|| {
        let mut desk = desk();
        desk.rung = true;
        drop(desk);
        BELL.notify_all();
    });
    let mut watch = Watch::default();
    let mut scanned: Vec<AgentSessionSummary> = Vec::new();
    let mut read_at = 0;
    let mut fed_at = 0;
    let mut island_was_open = false;
    let mut active_at = current_unix_millis();
    loop {
        let settings = kernel::settings();
        let background = settings.read::<BackgroundSettings>();
        let window_ms = i64::from(background.agent_session_hours.clamp(1, 24)) * 60 * 60_000;
        let now = current_unix_millis();
        let (enabled, fed, rescan, attention) = {
            let mut desk = desk();
            desk.rung = false;
            desk.window_ms = window_ms;
            (desk.desired, desk.fed.take(), std::mem::take(&mut desk.rescan), desk.attention.clone())
        };
        let busy = scanned.iter().any(|session| matches!(session.phase, "running" | "waiting"));
        let every = if busy {
            busy_interval_ms(power_mode::runtime_state())
        } else if now - active_at >= RESTS_AFTER_MS {
            RESTING_MS
        } else {
            IDLE_MS
        };
        let island_open = entry::is_open(app);
        if std::mem::replace(&mut island_was_open, island_open) && !island_open {
            approval_hotkeys::set_agent_approval_hotkeys(app.clone(), Vec::new());
        }
        if !enabled {
            scanned.clear();
        } else if let Some((sessions, at)) = fed {
            (scanned, read_at, fed_at) = (sessions, at, at);
        } else if !page_reads(island_open, fed_at, now) && (rescan || now - read_at >= every) {
            if let Ok(home_dir) = crate::system::windows_home_dir() {
                scanned = host::local_and_remote(&home_dir, home, agent_dir, window_ms);
                read_at = now;
            }
        }
        if rescan || scanned.iter().any(|session| matches!(session.phase, "running" | "waiting")) {
            active_at = now;
        }

        let listed = if enabled { scanned.clone() } else { Vec::new() };
        let filters = SessionFilter::parse_all(settings.text(AGENT_SESSION_FILTERS_KEY));
        let sessions = shown_sessions(listed, &background.agent_hidden_providers, &filters, &attention);
        let prefs = prefs(&settings, &background);
        let step = watch.step(
            &Scene {
                sessions: &sessions,
                prefs: &prefs,
                island_open,
                paused: outlet::paused(),
                game_quiet: kernel::shell::game_quiet(),
                now,
                in_front: &|targets| sessions_in_front(agent_dir, &sessions, targets),
                away: &|minutes| is_away(minutes, crate::platform::session::is_locked(), crate::platform::session::idle_seconds()),
            },
            &attention,
        );
        carry_out(app, step, &prefs);
        let unseen = !attention.unseen_keys(&sessions).is_empty();
        LAST_LIST.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&sessions);

        let mut desk = desk();
        if !enabled {
            if desk.desired {
                continue;
            }
            if desk.generation == generation {
                desk.running = false;
            }
            run_guard.disarm();
            drop(desk);
            BELL.notify_all();
            return;
        }
        if desk.rung {
            continue;
        }
        let next_read = read_at + if page_reads(island_open, fed_at, now) { FED_FOR_MS } else { every };
        let wait = (next_read - current_unix_millis()).min(if unseen { FRONT_MS } else { RESTING_MS }).max(SHORTEST_MS);
        drop(BELL.wait_timeout_while(desk, Duration::from_millis(wait.unsigned_abs()), |desk| !desk.rung && desk.desired).unwrap_or_else(PoisonError::into_inner));
    }
}

pub(super) fn init(app: &AppHandle) {
    quota::init(app);
    let Ok(home) = crate::home_dir::fuyu_home(app.path()) else { return };
    let agent_dir = crate::home_dir::agent_home(app.path()).unwrap_or_else(|_| home.clone());
    let mut desk = desk();
    if desk.home.is_none() {
        let now = current_unix_millis();
        let earlier = std::mem::replace(&mut desk.attention, Attention::load(&home, now));
        desk.attention.join(earlier);
        desk.app = Some(app.clone());
        desk.home = Some(home);
        desk.agent_dir = Some(agent_dir);
    }
    spawn_locked(desk);
}

#[tauri::command]
pub async fn adopt_agent_seen_turns(seen: BTreeMap<String, i64>) -> SeenTurns {
    let mut desk = desk();
    desk.attention.begin(current_unix_millis());
    if desk.attention.adopt(seen) {
        save(&desk);
    }
    desk.attention.seen_turns()
}

#[tauri::command]
pub async fn mark_agent_session_seen(app: AppHandle, key: String, turn: i64) {
    let mut desk = desk();
    if !desk.attention.mark(&key, turn) {
        return;
    }
    save(&desk);
    let turns = desk.attention.seen_turns();
    ring(desk);
    tell_seen(&app, &turns);
}

#[tauri::command]
pub async fn report_agent_hidden_sessions(hidden: BTreeMap<String, i64>) {
    let mut desk = desk();
    if desk.attention.hide(hidden) {
        save(&desk);
        ring(desk);
    }
}
