use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::Duration,
};

use serde::Serialize;

use crate::system::power_mode::{self, PowerMode, PowerRuntimeState};

use super::{
    env::{self, windows_home_dir},
    failure_reason::SessionFailureReason,
    notifications, orca_sessions, remote_sessions, scan_hub, session_host, session_scan,
    sessions::AgentSessionSummary,
    snapshot::{self, AgentStatusSnapshot},
};
pub use super::host_usage::{
    cached_extra_usages, read_extra_usages, read_usage_prefs, report_cached_usage,
    report_hover_usage, report_usage, AgentUsageBalance, AgentUsageCredits, AgentUsagePrefs,
    AgentUsageReport, AgentUsageWallet, AgentUsageWindow, AgentUsages,
};

pub const HOST_CHANGED_EVENT: &str = "agents.changed";
const IDLE_WATCH_EVERY: Duration = Duration::from_secs(3);
const BUSY_WATCH_MS: i64 = 1_000;
const SAVER_BUSY_WATCH_MS: i64 = 3_000;
const IDLE_WATCH_MS: i64 = 3_000;
const QUIET_WATCH_MS: i64 = 10_000;
const QUIET_AFTER_MS: i64 = 60_000;
const DEFAULT_WINDOW_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_WATCH_CONNECTIONS: usize = 8;
pub const ACTIVITY_DEBOUNCE_MS: i64 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostServiceError {
    pub method: Option<&'static str>,
    pub code: &'static str,
    pub message: String,
}

impl HostServiceError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { method: None, code, message: message.into() }
    }

    pub fn bad_params(method: &'static str, message: impl Into<String>) -> Self {
        Self { method: Some(method), code: "bad_params", message: message.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionEntry {
    pub key: String,
    pub provider: String,
    pub session_id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub phase: String,
    pub light: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
    pub remote_host: Option<String>,
    pub listed: bool,
    pub unseen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub compacting: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub last_reply: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub turn_started_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub failure_reason: Option<SessionFailureReason>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub activity_kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentReportEntry {
    pub id: String,
    pub name: String,
    pub phase: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentSessions {
    pub sessions: Vec<AgentSessionEntry>,
    pub others: Vec<AgentReportEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub hidden_providers: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentFocus {
    pub found: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentRemoteHosts {
    pub hosts: Vec<remote_sessions::RemoteHostStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AgentWatch {
    pub watching: bool,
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
    failure_reason: Option<SessionFailureReason>,
    model: Option<String>,
    activity_kind: Option<String>,
}

impl SessionDigest {
    fn same_core(&self, other: &Self) -> bool {
        self.key == other.key
            && self.title == other.title
            && self.cwd == other.cwd
            && self.phase == other.phase
            && self.light == other.light
            && self.remote_host == other.remote_host
            && self.listed == other.listed
            && self.compacting == other.compacting
            && self.last_reply == other.last_reply
            && self.turn_started_at == other.turn_started_at
            && self.failure_reason == other.failure_reason
            && self.model == other.model
    }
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
static ACTIVITY_SUBSCRIBED: AtomicBool = AtomicBool::new(false);
static LAST_SCAN_MS: AtomicI64 = AtomicI64::new(0);
static WINDOW_MS: AtomicI64 = AtomicI64::new(DEFAULT_WINDOW_MS);
static BUSY: AtomicBool = AtomicBool::new(false);
static LAST_ACTIVE_MS: AtomicI64 = AtomicI64::new(0);
static SEEN: Mutex<Option<HostDigest>> = Mutex::new(None);
static ACTIVITY_EMITTED: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());
static WATCHER: Mutex<WatchSlot> = Mutex::new(WatchSlot {
    watcher: None,
    owner_connection: None,
    hooked_connection: None,
    last_seq: Vec::new(),
});

pub fn notify_changed() {
    if WATCHING.load(Ordering::Relaxed) {
        #[cfg(test)]
        TEST_NOTIFIED.with(|count| count.set(count.get() + 1));
        env::emit_to_plugin_host(HOST_CHANGED_EVENT, serde_json::json!({}));
    }
}

pub fn local_and_remote(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> Vec<AgentSessionSummary> {
    scan_sessions(home_dir, app_dir, agent_dir, window_ms, true)
}

fn scan_sessions(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64, with_hosts: bool) -> Vec<AgentSessionSummary> {
    let notified = notifications::notified(agent_dir, snapshot::current_unix_millis());
    let mut sessions = session_scan::list_sessions_notified(home_dir, agent_dir, &notified, window_ms);
    if with_hosts {
        session_host::attach_hosts(home_dir, Some(agent_dir), &mut sessions);
    }
    sessions.extend(remote_sessions::sessions(app_dir, window_ms));
    let is_active = |phase: &str| matches!(phase, "running" | "waiting");
    sessions.sort_by_key(|session| (!is_active(session.phase), -session.updated_at));
    sessions
}

pub fn switched_on() -> Result<(), HostServiceError> {
    if env::agent_switched_on() {
        Ok(())
    } else {
        Err(HostServiceError::new("inactive", "The agents plugin is switched off."))
    }
}

pub fn dirs() -> Result<(PathBuf, PathBuf), HostServiceError> {
    let app_dir = fuyu_base::home_dir::current()
        .ok_or_else(|| HostServiceError::new("failed", "The data folder is not ready yet."))?
        .to_path_buf();
    let agent_dir = env::real_home()
        .filter(|_| env::dev_lane().is_some())
        .unwrap_or_else(|| app_dir.clone());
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

fn activity_kind(session: &AgentSessionSummary, light: &str) -> Option<String> {
    if light != "working" {
        return None;
    }
    let name = session.current_tool.as_ref()?.name.trim().to_ascii_lowercase();
    let kind = match name.as_str() {
        "read" | "read_file" | "view" | "view_file" | "open_file" | "readfile" | "cat"
        | "ls" | "list" | "list_dir" | "list_directory" | "list_files"
        | "webfetch" | "web_fetch" | "fetch" | "read_url" | "open_url" => "reading",
        "edit" | "multiedit" | "str_replace" | "str_replace_editor" | "replace"
        | "edit_file" | "apply_patch" | "patch" | "search_replace" | "notebookedit"
        | "write" | "write_file" | "create_file" | "writefile" => "editing",
        "bash" | "shell" | "exec_command" | "run_shell_command" | "local_shell"
        | "run_terminal_cmd" | "execute_command" | "terminal" => "running",
        "grep" | "glob" | "search" | "grep_search" | "find" | "file_search"
        | "codebase_search" | "search_files" | "rg"
        | "websearch" | "web_search" | "google_search" | "search_web" => "searching",
        "task" | "agent" | "spawn_agent" | "subagent" | "todowrite" | "update_plan"
        | "todo_write" | "write_todos" | "update_steps" | "mcp__ccd_turn__update_plan"
        | "taskcreate" | "taskupdate" | "think" | "thinking" => "thinking",
        _ => return None,
    };
    Some(kind.to_owned())
}

fn entry_ref(session: &AgentSessionSummary) -> AgentSessionEntry {
    let light = light(session).to_owned();
    let activity_kind = activity_kind(session, &light);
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
        failure_reason: (session.phase == "failed").then_some(session.failure_reason).flatten(),
        model: session.model.as_deref().map(str::trim).filter(|model| !model.is_empty()).map(str::to_owned),
        activity_kind,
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

pub fn session_window_ms() -> i64 {
    WINDOW_MS.load(Ordering::Relaxed)
}

pub fn sessions_in(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> AgentSessions {
    let sessions = scan_sessions(home_dir, app_dir, agent_dir, window_ms, false).into_iter().map(entry).collect();
    let others = others_from(super::read_agent_status_in(agent_dir));
    AgentSessions { sessions, others, hidden_providers: None }
}

pub fn mark_hidden(mut answer: AgentSessions, hidden_providers: &[String]) -> AgentSessions {
    answer.hidden_providers = (!hidden_providers.is_empty()).then(|| hidden_providers.to_vec());
    answer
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
                failure_reason: session.failure_reason,
                model: session.model.clone(),
                activity_kind: session.activity_kind.clone(),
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

fn set_emitted_at(emitted: &mut Vec<(String, i64)>, key: &str, now_ms: i64) {
    if let Some((_, ts)) = emitted.iter_mut().find(|(k, _)| k == key) {
        *ts = now_ms;
    } else {
        emitted.push((key.to_owned(), now_ms));
    }
}

fn last_emitted_at(emitted: &[(String, i64)], key: &str) -> Option<i64> {
    emitted.iter().find(|(k, _)| k == key).map(|(_, ts)| *ts)
}

fn record_change_at(
    seen: &mut Option<HostDigest>,
    next: HostDigest,
    activity_subscribed: bool,
    emitted: &mut Vec<(String, i64)>,
    now_ms: i64,
) -> bool {
    let Some(prev) = seen.as_mut() else {
        *seen = Some(next);
        return false;
    };
    let core_changed = prev.others != next.others
        || prev.sessions.len() != next.sessions.len()
        || prev.sessions.iter().zip(next.sessions.iter()).any(|(a, b)| !a.same_core(b));
    if core_changed {
        emitted.retain(|(k, _)| next.sessions.iter().any(|s| s.key == *k));
        for session in &next.sessions {
            let prev_kind = prev.sessions.iter().find(|s| s.key == session.key).and_then(|s| s.activity_kind.as_deref());
            if session.activity_kind.as_deref() != prev_kind && session.activity_kind.is_some() {
                set_emitted_at(emitted, &session.key, now_ms);
            }
        }
        *seen = Some(next);
        return true;
    }
    if !activity_subscribed {
        return false;
    }
    let mut emitted_any = false;
    for (prev_session, next_session) in prev.sessions.iter_mut().zip(next.sessions.iter()) {
        if prev_session.activity_kind == next_session.activity_kind {
            continue;
        }
        let eligible = match last_emitted_at(emitted, &next_session.key) {
            Some(last) => now_ms.saturating_sub(last) >= ACTIVITY_DEBOUNCE_MS,
            None => true,
        };
        if eligible {
            prev_session.activity_kind = next_session.activity_kind.clone();
            set_emitted_at(emitted, &next_session.key, now_ms);
            emitted_any = true;
        }
    }
    emitted_any
}

#[cfg(test)]
fn record_change(seen: &mut Option<HostDigest>, next: HostDigest) -> bool {
    let mut emitted = Vec::new();
    record_change_at(seen, next, false, &mut emitted, 0)
}

fn observe_digest(next: HostDigest, now_ms: i64) -> bool {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut emitted = ACTIVITY_EMITTED.lock().unwrap_or_else(PoisonError::into_inner);
    let activity = ACTIVITY_SUBSCRIBED.load(Ordering::Relaxed);
    record_change_at(&mut seen, next, activity, &mut emitted, now_ms)
}

pub fn is_busy(answer: &AgentSessions, now: i64) -> bool {
    answer.sessions.iter().any(|session| orca_sessions::keeps_busy(&session.phase, &session.session_id, now))
        || answer.others.iter().any(|other| matches!(other.phase.as_str(), "running" | "waiting"))
}

fn observe(answer: &AgentSessions) {
    let now = snapshot::current_unix_millis();
    LAST_SCAN_MS.store(now, Ordering::Relaxed);
    let busy = is_busy(answer, now);
    BUSY.store(busy, Ordering::Relaxed);
    let changed = observe_digest(digest_of(answer), now);
    if busy || changed {
        LAST_ACTIVE_MS.store(now, Ordering::Relaxed);
    }
    if changed {
        notify_changed();
    }
}

pub fn observe_scan(raw_sessions: &[AgentSessionSummary], agent_dir: &Path, window_ms: i64) {
    WINDOW_MS.store(window_ms, Ordering::Relaxed);
    if !WATCHING.load(Ordering::Relaxed) {
        return;
    }
    observe(&answer_from(raw_sessions, agent_dir));
}

fn answer_from(raw_sessions: &[AgentSessionSummary], agent_dir: &Path) -> AgentSessions {
    let sessions = raw_sessions.iter().map(entry_ref).collect();
    let others = others_from(super::read_agent_status_in(agent_dir));
    AgentSessions { sessions, others, hidden_providers: None }
}

fn watch_interval_ms(busy: bool, last_active_ms: i64, now: i64, power: PowerRuntimeState) -> i64 {
    if busy {
        match (power.mode, power.active) {
            (PowerMode::Saver, false) => SAVER_BUSY_WATCH_MS,
            _ => BUSY_WATCH_MS,
        }
    } else if now.saturating_sub(last_active_ms) >= QUIET_AFTER_MS {
        QUIET_WATCH_MS
    } else {
        IDLE_WATCH_MS
    }
}

fn current_interval_ms(now: i64) -> i64 {
    watch_interval_ms(
        BUSY.load(Ordering::Relaxed),
        LAST_ACTIVE_MS.load(Ordering::Relaxed),
        now,
        power_mode::runtime_state(),
    )
}

fn run_watcher(stop: &AtomicBool) {
    let current_thread = thread::current();
    let _power_wake = power_mode::on_change(move || {
        current_thread.unpark();
    });
    let mut status_last: Option<AgentStatusSnapshot> = None;
    let mut last_session_check_ms = 0_i64;
    while !stop.load(Ordering::SeqCst) {
        if !env::agent_switched_on() {
            status_last = None;
            *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
            thread::park_timeout(IDLE_WATCH_EVERY);
            continue;
        }
        if let (Ok((app_dir, agent_dir)), Ok(home_dir)) = (dirs(), windows_home_dir()) {
            if !env::status_watch_running() {
                let snapshot = super::read_agent_status_in(&agent_dir);
                let had_baseline = status_last.is_some();
                if snapshot::snapshot_changed(status_last.as_ref(), &snapshot) {
                    status_last = Some(snapshot);
                    if had_baseline {
                        last_session_check_ms = 0;
                        notify_changed();
                    }
                }
            }
            let now = snapshot::current_unix_millis();
            let interval_ms = current_interval_ms(now);
            let recent_scan = now.saturating_sub(LAST_SCAN_MS.load(Ordering::Relaxed)) < interval_ms;
            if !recent_scan && now.saturating_sub(last_session_check_ms) >= interval_ms {
                last_session_check_ms = now;
                let read = scan_hub::read(&home_dir, &app_dir, &agent_dir, session_window_ms(), interval_ms);
                observe(&answer_from(&read.scanned.raw, &agent_dir));
            }
        }
        if !stop.load(Ordering::SeqCst) {
            let wait = current_interval_ms(snapshot::current_unix_millis());
            thread::park_timeout(Duration::from_millis(u64::try_from(wait).unwrap_or(1_000)));
        }
    }
}

fn stop_slot(slot: &mut WatchSlot) {
    WATCHING.store(false, Ordering::SeqCst);
    ACTIVITY_SUBSCRIBED.store(false, Ordering::SeqCst);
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
    LAST_ACTIVE_MS.store(snapshot::current_unix_millis(), Ordering::Relaxed);
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
    ACTIVITY_EMITTED.lock().unwrap_or_else(PoisonError::into_inner).clear();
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

pub fn set_watching_for_connection(watching: bool, connection_id: Option<u64>, seq: Option<u64>) -> Result<bool, String> {
    set_watching_with_activity(watching, false, connection_id, seq)
}

pub fn set_watching_with_activity(watching: bool, activity: bool, connection_id: Option<u64>, seq: Option<u64>) -> Result<bool, String> {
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
        ACTIVITY_SUBSCRIBED.store(activity, Ordering::SeqCst);
        if !activity {
            ACTIVITY_EMITTED.lock().unwrap_or_else(PoisonError::into_inner).clear();
        }
        slot.owner_connection = connection_id;
        let needs_hook = connection_id.is_some() && slot.hooked_connection != connection_id;
        if needs_hook {
            slot.hooked_connection = connection_id;
        }
        return Ok(needs_hook);
    }
    reset_watch_state();
    WATCHING.store(true, Ordering::SeqCst);
    ACTIVITY_SUBSCRIBED.store(activity, Ordering::SeqCst);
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

pub fn on_host_disconnected(connection_id: u64) {
    let mut slot = WATCHER.lock().unwrap_or_else(PoisonError::into_inner);
    slot.last_seq.retain(|(known, _)| *known != connection_id);
    if slot.hooked_connection == Some(connection_id) {
        slot.hooked_connection = None;
    }
    if slot.owner_connection == Some(connection_id) {
        stop_slot(&mut slot);
    }
}

pub fn is_watching() -> bool {
    WATCHING.load(Ordering::SeqCst)
}

pub fn has_baseline() -> bool {
    SEEN.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

pub fn watcher_stop_flag() -> Option<std::sync::Weak<AtomicBool>> {
    WATCHER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .watcher
        .as_ref()
        .map(|handle| Arc::downgrade(&handle.stop))
}

pub fn label<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
}

pub fn sessions_for_host_in(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> AgentSessions {
    let current = sessions_in(home_dir, app_dir, agent_dir, window_ms);
    if WATCHING.load(Ordering::Relaxed) {
        observe(&current);
    }
    current
}

pub const SHARED_MAX_AGE_MS: i64 = 2_000;

pub fn sessions_for_host_shared(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> AgentSessions {
    let read = scan_hub::read(home_dir, app_dir, agent_dir, window_ms, SHARED_MAX_AGE_MS);
    let current = answer_from(&read.scanned.raw, agent_dir);
    if WATCHING.load(Ordering::Relaxed) {
        observe(&current);
    }
    current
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
#[path = "host_tests.rs"]
mod tests;
