use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::Duration,
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::{
    background, codex_usage, focus, notifications, remote_sessions, session_host, session_scan,
    sessions::AgentSessionSummary, snapshot::AgentStatusSnapshot, usage,
};
use crate::system::windows_home_dir;

const HOST_CHANGED_EVENT: &str = "agents.changed";
const IDLE_WATCH_EVERY: Duration = Duration::from_secs(3);
const BUSY_WATCH_MS: i64 = 1_000;
const IDLE_WATCH_MS: i64 = 3_000;
const QUIET_WATCH_MS: i64 = 10_000;
const QUIET_AFTER_MS: i64 = 60_000;
const DEFAULT_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_WATCH_CONNECTIONS: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentSessionEntry {
    key: String,
    provider: String,
    session_id: String,
    title: Option<String>,
    cwd: Option<String>,
    phase: String,
    light: String,
    #[cfg_attr(test, ts(type = "number"))]
    updated_at: i64,
    remote_host: Option<String>,
    listed: bool,
    unseen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    compacting: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    last_reply: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional, type = "number"))]
    turn_started_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentReportEntry {
    id: String,
    name: String,
    phase: String,
    #[cfg_attr(test, ts(type = "number"))]
    updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentSessions {
    sessions: Vec<AgentSessionEntry>,
    others: Vec<AgentReportEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentUsageWindow {
    name: String,
    used: f64,
    #[cfg_attr(test, ts(type = "number | null"))]
    resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentUsageReport {
    #[cfg_attr(test, ts(type = "number | null"))]
    updated_at: Option<i64>,
    five_hour: Option<AgentUsageWindow>,
    seven_day: Option<AgentUsageWindow>,
    models: Vec<AgentUsageWindow>,
    plan: Option<String>,
    source: String,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentUsages {
    claude: Option<AgentUsageReport>,
    codex: Option<AgentUsageReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentFocus {
    found: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentRemoteHosts {
    hosts: Vec<remote_sessions::RemoteHostStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentWatch {
    watching: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SessionDigest {
    key: String,
    title: Option<String>,
    cwd: Option<String>,
    phase: String,
    light: String,
    remote_host: Option<String>,
    listed: bool,
    compacting: Option<bool>,
    last_reply: Option<String>,
    turn_started_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReportDigest {
    id: String,
    name: String,
    phase: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HostDigest {
    sessions: Vec<SessionDigest>,
    others: Vec<ReportDigest>,
}

struct WatcherHandle {
    stop: Arc<AtomicBool>,
    thread: thread::Thread,
}

#[derive(Default)]
struct WatchSlot {
    watcher: Option<WatcherHandle>,
    owner_connection: Option<u64>,
    hooked_connection: Option<u64>,
    last_seq: Vec<(u64, u64)>,
}

static WATCHING: AtomicBool = AtomicBool::new(false);
static LAST_SCAN_MS: AtomicI64 = AtomicI64::new(0);
static WINDOW_MS: AtomicI64 = AtomicI64::new(DEFAULT_WINDOW_MS);
static BUSY: AtomicBool = AtomicBool::new(false);
static LAST_ACTIVE_MS: AtomicI64 = AtomicI64::new(0);
static SEEN: Mutex<Option<HostDigest>> = Mutex::new(None);
static WATCHER: Mutex<WatchSlot> = Mutex::new(WatchSlot {
    watcher: None,
    owner_connection: None,
    hooked_connection: None,
    last_seq: Vec::new(),
});

pub(super) fn notify_changed() {
    if WATCHING.load(Ordering::Relaxed) {
        #[cfg(test)]
        TEST_NOTIFIED.with(|count| count.set(count.get() + 1));
        crate::plugin_kernel::emit_to_host(HOST_CHANGED_EVENT, serde_json::json!({}));
    }
}

pub(super) fn local_and_remote(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> Vec<AgentSessionSummary> {
    scan_sessions(home_dir, app_dir, agent_dir, window_ms, true)
}

fn scan_sessions(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64, with_hosts: bool) -> Vec<AgentSessionSummary> {
    let waiting = notifications::waiting_notifications(agent_dir);
    let mut sessions = session_scan::list_sessions(home_dir, Some(agent_dir), &waiting, window_ms);
    if with_hosts {
        session_host::attach_hosts(home_dir, Some(agent_dir), &mut sessions);
    }
    sessions.extend(remote_sessions::sessions(app_dir, window_ms));
    let is_active = |phase: &str| matches!(phase, "running" | "waiting");
    sessions.sort_by_key(|session| (!is_active(session.phase), -session.updated_at));
    sessions
}

pub(super) fn switched_on() -> Result<(), ServeError> {
    if background::switched_on() {
        Ok(())
    } else {
        Err(ServeError::new("inactive", "The agents plugin is switched off."))
    }
}

pub(super) fn dirs() -> Result<(PathBuf, PathBuf), ServeError> {
    let app_dir = crate::home_dir::current().ok_or_else(|| ServeError::new("failed", "The data folder is not ready yet."))?.to_path_buf();
    let agent_dir = crate::home_dir::real_home().filter(|_| crate::dev_lane::lane().is_some()).unwrap_or_else(|| app_dir.clone());
    Ok((app_dir, agent_dir))
}

fn light(session: &AgentSessionSummary) -> &'static str {
    match session.phase {
        "waiting" => "needs",
        "running" => "working",
        "stale" => "stale",
        "failed" => "failed",
        _ => match session.reply_marker {
            Some("yourTurn") => "yourTurn",
            Some("background") => "working",
            Some(_) => "done",
            None if session.reply_asks => "yourTurn",
            None if session.background_tasks > 0 => "working",
            None => "done",
        },
    }
}

const LAST_REPLY_CHARS: usize = 120;

fn one_line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() <= LAST_REPLY_CHARS {
        return Some(line);
    }
    let cut: String = line.chars().take(LAST_REPLY_CHARS - 1).collect();
    Some(format!("{}…", cut.trim_end()))
}

fn entry(session: AgentSessionSummary) -> AgentSessionEntry {
    entry_ref(&session)
}

fn entry_ref(session: &AgentSessionSummary) -> AgentSessionEntry {
    let light = light(session).to_owned();
    AgentSessionEntry {
        key: format!("{}:{}", session.provider, session.session_id),
        provider: session.provider.to_owned(),
        session_id: session.session_id.clone(),
        title: session.title.clone(),
        cwd: session.cwd.clone(),
        phase: session.phase.to_owned(),
        light,
        updated_at: session.updated_at,
        remote_host: session.remote_host.clone(),
        listed: !session.closed,
        unseen: false,
        compacting: session.compacting.then_some(true),
        last_reply: session.last_message.as_deref().and_then(one_line),
        turn_started_at: session.turn_started_at,
    }
}

fn others_from(snapshot: AgentStatusSnapshot) -> Vec<AgentReportEntry> {
    snapshot
        .others
        .into_iter()
        .map(|other| AgentReportEntry {
            id: other.id,
            name: other.name,
            phase: other.phase,
            updated_at: other.updated_at,
        })
        .collect()
}

pub(super) fn session_window_ms() -> i64 {
    WINDOW_MS.load(Ordering::Relaxed)
}

pub(super) fn sessions_in(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> AgentSessions {
    let sessions = scan_sessions(home_dir, app_dir, agent_dir, window_ms, false).into_iter().map(entry).collect();
    let others = others_from(super::read_agent_status_in(agent_dir));
    AgentSessions { sessions, others }
}

fn digest_of(answer: &AgentSessions) -> HostDigest {
    HostDigest {
        sessions: answer
            .sessions
            .iter()
            .map(|session| SessionDigest {
                key: session.key.clone(),
                title: session.title.clone(),
                cwd: session.cwd.clone(),
                phase: session.phase.clone(),
                light: session.light.clone(),
                remote_host: session.remote_host.clone(),
                listed: session.listed,
                compacting: session.compacting,
                last_reply: session.last_reply.clone(),
                turn_started_at: session.turn_started_at,
            })
            .collect(),
        others: answer
            .others
            .iter()
            .map(|other| ReportDigest {
                id: other.id.clone(),
                name: other.name.clone(),
                phase: other.phase.clone(),
            })
            .collect(),
    }
}

fn record_change(seen: &mut Option<HostDigest>, next: HostDigest) -> bool {
    let had_baseline = seen.is_some();
    if seen.as_ref() == Some(&next) {
        return false;
    }
    *seen = Some(next);
    had_baseline
}

fn observe_digest(next: HostDigest) -> bool {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    record_change(&mut seen, next)
}

fn is_busy(answer: &AgentSessions) -> bool {
    answer.sessions.iter().any(|session| matches!(session.phase.as_str(), "running" | "waiting"))
        || answer.others.iter().any(|other| matches!(other.phase.as_str(), "running" | "waiting"))
}

fn observe(answer: &AgentSessions) {
    let now = super::snapshot::current_unix_millis();
    LAST_SCAN_MS.store(now, Ordering::Relaxed);
    let busy = is_busy(answer);
    BUSY.store(busy, Ordering::Relaxed);
    let changed = observe_digest(digest_of(answer));
    if busy || changed {
        LAST_ACTIVE_MS.store(now, Ordering::Relaxed);
    }
    if changed {
        notify_changed();
    }
}

pub(super) fn observe_scan(raw_sessions: &[AgentSessionSummary], agent_dir: &Path, window_ms: i64) {
    WINDOW_MS.store(window_ms, Ordering::Relaxed);
    super::notices::feed(raw_sessions, window_ms);
    if !WATCHING.load(Ordering::Relaxed) {
        return;
    }
    let sessions = raw_sessions.iter().map(entry_ref).collect();
    let others = others_from(super::read_agent_status_in(agent_dir));
    observe(&AgentSessions { sessions, others });
}

fn watch_interval_ms(busy: bool, last_active_ms: i64, now: i64) -> i64 {
    if busy {
        BUSY_WATCH_MS
    } else if now.saturating_sub(last_active_ms) >= QUIET_AFTER_MS {
        QUIET_WATCH_MS
    } else {
        IDLE_WATCH_MS
    }
}

fn current_interval_ms(now: i64) -> i64 {
    watch_interval_ms(BUSY.load(Ordering::Relaxed), LAST_ACTIVE_MS.load(Ordering::Relaxed), now)
}

fn run_watcher(stop: &AtomicBool) {
    let mut status_last: Option<super::snapshot::AgentStatusSnapshot> = None;
    let mut last_session_check_ms = 0_i64;
    while !stop.load(Ordering::SeqCst) {
        if !background::switched_on() {
            status_last = None;
            *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
            thread::park_timeout(IDLE_WATCH_EVERY);
            continue;
        }
        if let (Ok((app_dir, agent_dir)), Ok(home_dir)) = (dirs(), windows_home_dir()) {
            if !super::status_watch::is_running() {
                let snapshot = super::read_agent_status_in(&agent_dir);
                let had_baseline = status_last.is_some();
                if super::status_watch::snapshot_changed(status_last.as_ref(), &snapshot) {
                    status_last = Some(snapshot);
                    if had_baseline {
                        last_session_check_ms = 0;
                        notify_changed();
                    }
                }
            }
            let now = super::snapshot::current_unix_millis();
            let interval_ms = current_interval_ms(now);
            let recent_scan = now.saturating_sub(LAST_SCAN_MS.load(Ordering::Relaxed)) < interval_ms;
            if !recent_scan && now.saturating_sub(last_session_check_ms) >= interval_ms {
                last_session_check_ms = now;
                observe(&sessions_in(&home_dir, &app_dir, &agent_dir, session_window_ms()));
            }
        }
        if !stop.load(Ordering::SeqCst) {
            let wait = current_interval_ms(super::snapshot::current_unix_millis());
            thread::park_timeout(Duration::from_millis(u64::try_from(wait).unwrap_or(1_000)));
        }
    }
}

fn stop_slot(slot: &mut WatchSlot) {
    WATCHING.store(false, Ordering::SeqCst);
    slot.owner_connection = None;
    if let Some(old) = slot.watcher.take() {
        old.stop.store(true, Ordering::SeqCst);
        old.thread.unpark();
    }
    reset_watch_state();
}

fn reset_watch_state() {
    LAST_SCAN_MS.store(0, Ordering::Relaxed);
    BUSY.store(false, Ordering::Relaxed);
    LAST_ACTIVE_MS.store(super::snapshot::current_unix_millis(), Ordering::Relaxed);
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn is_stale(slot: &mut WatchSlot, connection_id: Option<u64>, seq: Option<u64>) -> bool {
    let (Some(connection), Some(seq)) = (connection_id, seq) else {
        return false;
    };
    match slot.last_seq.iter_mut().find(|(known, _)| *known == connection) {
        Some((_, last)) if seq <= *last => return true,
        Some((_, last)) => *last = seq,
        None => {
            if slot.last_seq.len() >= MAX_WATCH_CONNECTIONS {
                slot.last_seq.remove(0);
            }
            slot.last_seq.push((connection, seq));
        }
    }
    false
}

fn set_watching_for_connection(watching: bool, connection_id: Option<u64>, seq: Option<u64>) -> Result<bool, String> {
    let mut slot = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
    if is_stale(&mut slot, connection_id, seq) {
        return Ok(false);
    }
    if !watching {
        if connection_id.is_none() || slot.owner_connection == connection_id || slot.owner_connection.is_none() {
            stop_slot(&mut slot);
        }
        return Ok(false);
    }
    if slot.watcher.is_some() && slot.owner_connection != connection_id {
        stop_slot(&mut slot);
    }
    if slot.watcher.is_some() {
        slot.owner_connection = connection_id;
        let needs_hook = connection_id.is_some() && slot.hooked_connection != connection_id;
        if needs_hook {
            slot.hooked_connection = connection_id;
        }
        return Ok(needs_hook);
    }
    reset_watch_state();
    WATCHING.store(true, Ordering::SeqCst);
    let stop = Arc::new(AtomicBool::new(false));
    let running = Arc::clone(&stop);
    let handle = match thread::Builder::new().name("agents-host-watch".into()).spawn(move || run_watcher(&running)) {
        Ok(handle) => handle,
        Err(error) => {
            WATCHING.store(false, Ordering::SeqCst);
            return Err(format!("could not start the agents host watcher: {error}"));
        }
    };
    slot.watcher = Some(WatcherHandle {
        stop,
        thread: handle.thread().clone(),
    });
    slot.owner_connection = connection_id;
    let needs_hook = connection_id.is_some() && slot.hooked_connection != connection_id;
    if needs_hook {
        slot.hooked_connection = connection_id;
    }
    Ok(needs_hook)
}

fn on_host_disconnected(connection_id: u64) {
    let mut slot = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
    slot.last_seq.retain(|(known, _)| *known != connection_id);
    if slot.hooked_connection == Some(connection_id) {
        slot.hooked_connection = None;
    }
    if slot.owner_connection == Some(connection_id) {
        stop_slot(&mut slot);
    }
}

fn label<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
}

fn window(window: usage::UsageWindow) -> AgentUsageWindow {
    AgentUsageWindow { name: window.name, used: window.used, resets_at: window.resets_at }
}

fn report(usage: usage::AgentUsage) -> AgentUsageReport {
    AgentUsageReport {
        updated_at: usage.updated_at,
        five_hour: usage.five_hour.map(window),
        seven_day: usage.seven_day.map(window),
        models: usage.models.into_iter().map(window).collect(),
        plan: usage.plan,
        source: label(&usage.source),
        error: usage.error.map(|error| label(&error.kind)),
    }
}

pub(super) fn sessions_for_host_in(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> AgentSessions {
    let current = sessions_in(home_dir, app_dir, agent_dir, window_ms);
    if WATCHING.load(Ordering::Relaxed) {
        observe(&current);
    }
    current
}

#[host_service("agents.sessions")]
fn sessions_for_host() -> Result<AgentSessions, ServeError> {
    switched_on()?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(sessions_for_host_in(&home_dir, &app_dir, &agent_dir, session_window_ms()))
}

#[host_service("agents.watch")]
fn watch_for_host(call: &plugin_base::Call, watching: bool, seq: Option<u64>) -> Result<AgentWatch, ServeError> {
    let connection_id = call.connection_id();
    if watching && !call.peer_gone() {
        switched_on()?;
    }
    let wanted = watching && !call.peer_gone();
    let needs_hook = set_watching_for_connection(wanted, Some(connection_id), seq).map_err(|error| ServeError::new("failed", error))?;
    if needs_hook {
        call.on_peer_gone(move || on_host_disconnected(connection_id));
    }
    Ok(AgentWatch { watching: WATCHING.load(Ordering::SeqCst) })
}

#[host_service("agents.usage", timeout_ms = 60000)]
async fn usage_for_host() -> Result<AgentUsages, ServeError> {
    switched_on()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let agent_dir = dirs().ok().map(|(_, agent_dir)| agent_dir);
    let claude = usage::claude_usage(&home_dir, agent_dir.as_deref()).await.map_err(|error| ServeError::new("failed", error))?.map(report);
    let codex = codex_usage::read_usage(&home_dir).map(fuyu_kernel::agent_status::usage::AgentUsage::into_typed).map(report);
    Ok(AgentUsages { claude, codex })
}

#[host_service("agents.focus")]
fn focus_for_host(provider: String, session_id: Option<String>, cwd: Option<String>, title: Option<String>) -> Result<AgentFocus, ServeError> {
    if provider.is_empty() {
        return Err(ServeError::bad_params("agents.focus", "provider names the agent, for example claudeCode"));
    }
    switched_on()?;
    let (_, agent_dir) = dirs()?;
    let focused = focus::focus_session(Some(&agent_dir), &provider, cwd.as_deref(), title.as_deref(), session_id.as_deref());
    Ok(AgentFocus { found: focused.found })
}

#[host_service("agents.remoteHosts")]
fn remote_hosts_for_host() -> Result<AgentRemoteHosts, ServeError> {
    switched_on()?;
    let (app_dir, _) = dirs()?;
    Ok(AgentRemoteHosts { hosts: remote_sessions::statuses(&app_dir) })
}

#[cfg(test)]
thread_local! {
    static TEST_NOTIFIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn notified_count_for_test() -> usize {
    TEST_NOTIFIED.with(std::cell::Cell::get)
}

#[cfg(test)]
static WATCH_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(super) fn watch_test_lock() -> std::sync::MutexGuard<'static, ()> {
    WATCH_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
fn set_watching(watching: bool) -> Result<(), String> {
    set_watching_for_connection(watching, None, None).map(|_| ())
}

#[cfg(test)]
pub(super) fn set_watching_for_test(watching: bool) {
    assert!(set_watching(watching).is_ok());
}

#[cfg(test)]
pub(super) fn is_watching_for_test() -> bool {
    WATCHING.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(super) fn watcher_token_for_test() -> Option<std::sync::Weak<AtomicBool>> {
    WATCHER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .watcher
        .as_ref()
        .map(|handle| Arc::downgrade(&handle.stop))
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
