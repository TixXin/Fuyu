use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::SystemTime,
};

use super::claude_desktop;
use super::claude_statusline;
use super::context_window::claude_percent;
use super::codex;
use super::codex_threads::{self, Thread};
use super::markers::AGENT_RUNNING_STALE_AFTER_MS;
use super::notifications::{compacting_sessions, is_waiting, SavedNotifications, WaitingNotifications};
use super::session_host::codex_host;
use super::session_process::running_sessions_in;
use super::session_files;
use super::session_records;
use super::sessions::{
    claude_turn_started_at, codex_originator, codex_user_prompt, expire_stale_background, parse_claude_tail,
    parse_codex_meta, parse_codex_tail, record_cwd, session_phase, AgentSessionSummary, SessionTail, TurnState,
};
use super::snapshot::{current_unix_millis, system_time_to_unix_millis};
use super::title::{codex_thread_name, folder_title, user_prompt_in_record};
use super::harness::{self, ScanRoots};
use super::workbuddy;

pub const ACTIVE_WINDOW_MS: i64 = 2 * 60 * 60 * 1000;
const MAX_SESSIONS: usize = 12;
const MAX_CACHED_SESSIONS: usize = 128;
const SESSION_CACHE_TTL_MS: i64 = 10 * 60 * 1000;
const REGISTRY_GRACE_MS: i64 = 30_000;
const TAIL_BYTES: u64 = 256 * 1024;
const TURN_START_TAIL_BYTES: u64 = 2 * 1024 * 1024;
const HEAD_BYTES: u64 = 4 * 1024 * 1024;

static SESSION_CACHE: Mutex<SessionCache> = Mutex::new(SessionCache::new());

pub fn clear_cache() {
    let mut cache = SESSION_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache.sessions = None;
}

pub fn list_sessions(
    home_dir: &Path,
    app_dir: Option<&Path>,
    waiting: &WaitingNotifications,
    window_ms: i64,
) -> Vec<AgentSessionSummary> {
    let compacting = app_dir.map(|dir| compacting_sessions(dir, current_unix_millis())).unwrap_or_default();
    scan(home_dir, app_dir, waiting, &compacting, window_ms, None)
}

pub fn list_mirrored_sessions(
    home_dir: &Path,
    saved: &SavedNotifications,
    window_ms: i64,
    registry: Option<HashSet<String>>,
) -> Vec<AgentSessionSummary> {
    scan(home_dir, None, &saved.waiting, &saved.compacting, window_ms, registry)
}

fn scan(
    home_dir: &Path,
    app_dir: Option<&Path>,
    waiting: &WaitingNotifications,
    compacting: &HashMap<String, i64>,
    window_ms: i64,
    registry: Option<HashSet<String>>,
) -> Vec<AgentSessionSummary> {
    let now = current_unix_millis();
    let mut sessions = Vec::new();

    let local = app_dir.is_some();
    let codex_home = if local { super::codex_usage::codex_home(home_dir) } else { home_dir.join(".codex") };
    let claude_home = if local { super::claude_code::config_dir(home_dir) } else { home_dir.join(".claude") };
    let codex_index = read_tail(&codex_home.join("session_index.jsonl"));
    let threads = codex_threads::recent_threads(&codex_home, now - window_ms).unwrap_or_default();
    let desktop = claude_desktop::sessions(home_dir, now - window_ms);
    let statusline = app_dir.and_then(claude_statusline::read_context_window);
    let mut live_claude = registry;
    let mut live_workbuddy = None;
    let mut workbuddy_running = None;
    let files = recent_session_files(home_dir, local, now, window_ms, &threads);
    let scanned: HashSet<PathBuf> = files.iter().map(|(_, path, _)| path.clone()).collect();
    {
        let mut cache = SESSION_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        for (provider, path, modified) in files {
            if let Some((mut summary, state)) =
                cache.summary(provider, &path, modified, codex_index.as_deref(), now)
            {
                match provider {
                    "codex" => {
                        let thread = threads.iter().find(|thread| thread.id == summary.session_id);
                        merge_thread(&mut summary, thread);
                    }
                    "claudeCode" => {
                        let session = desktop.get(&summary.session_id);
                        claude_desktop::merge(&mut summary, session);
                        if let Some((_, window)) = statusline.as_ref().filter(|(id, _)| *id == summary.session_id) {
                            summary.context_percent = summary.context_tokens.and_then(|tokens| claude_percent(tokens, *window));
                        }
                    }
                    _ => {}
                }
                let asked_user = is_waiting(waiting, &summary.session_id, summary.updated_at);
                let ended = has_ended(app_dir, &summary.session_id);
                summary.closed = ended.unwrap_or_else(|| match summary.provider {
                    "claudeCode" => left_registry(std::slice::from_ref(&claude_home), &summary, now, &mut live_claude),
                    workbuddy::PROVIDER => {
                        left_registry(&workbuddy::data_dirs(home_dir), &summary, now, &mut live_workbuddy)
                            && !*workbuddy_running.get_or_insert_with(workbuddy::app_running)
                    }
                    _ => false,
                });
                settle(&mut summary, state, asked_user, compacting, now, ended == Some(false));
                sessions.push(summary);
            }
        }
    }
    for thread in &threads {
        if sessions.iter().any(|session| session.session_id == thread.id) {
            continue;
        }
        let (mut summary, state) = codex_threads::sqlite_only_summary(&codex_home, thread);
        let (title, title_source) = pick_title(
            None,
            codex_index.as_deref().and_then(|index| codex_thread_name(index, &thread.id)).or_else(|| thread.name.clone()),
            thread.first_prompt.clone(),
            thread.cwd.as_deref().and_then(folder_title),
        );
        summary.title = title;
        summary.title_source = title_source;
        let ended = has_ended(app_dir, &summary.session_id);
        summary.closed = ended.unwrap_or(false);
        let asked_user = is_waiting(waiting, &summary.session_id, summary.updated_at);
        settle(&mut summary, state, asked_user, compacting, now, ended == Some(false));
        sessions.push(summary);
    }
    let roots = ScanRoots { home_dir, local_app_dir: app_dir };
    sessions.extend(harness::extra_sessions(&roots, now, window_ms));
    for session in &mut sessions {
        expire_stale_background(session, now, AGENT_RUNNING_STALE_AFTER_MS);
    }

    let is_active = |phase: &str| matches!(phase, "running" | "waiting");
    sessions.sort_by_key(|session| (!is_active(session.phase), -session.updated_at));
    sessions.truncate(MAX_SESSIONS);
    SESSION_CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .prune(home_dir, &scanned, &sessions, now, now - window_ms);
    sessions
}

fn settle(
    summary: &mut AgentSessionSummary,
    state: TurnState,
    asked_user: bool,
    compacting: &HashMap<String, i64>,
    now: i64,
    process_alive: bool,
) {
    let stale_after_ms = if summary.provider == codex::PROVIDER && process_alive {
        i64::MAX
    } else {
        AGENT_RUNNING_STALE_AFTER_MS
    };
    let ended = matches!(state, TurnState::Working | TurnState::AwaitingUser) && summary.closed;
    summary.compacting = compacting.contains_key(&summary.session_id) && !ended;
    summary.phase = if ended {
        "completed"
    } else if summary.compacting {
        "running"
    } else if state == TurnState::Working && asked_user {
        "waiting"
    } else {
        session_phase(state, now - summary.updated_at, stale_after_ms)
    };
    if summary.phase != "failed" {
        summary.failure_reason = None;
    }
    expire_stale_background(summary, now, stale_after_ms);
}

fn merge_thread(summary: &mut AgentSessionSummary, thread: Option<&Thread>) {
    let Some(thread) = thread else {
        return;
    };
    let named = matches!(summary.title_source, Some(TITLE_FROM_RENAME | TITLE_FROM_AGENT));
    if !named {
        if let Some(name) = thread.name.clone() {
            summary.title = Some(name);
            summary.title_source = Some(TITLE_FROM_AGENT);
        }
    }
    summary.cwd = summary.cwd.take().or_else(|| thread.cwd.clone());
    summary.model = summary.model.take().or_else(|| thread.model.clone());
    summary.effort = summary.effort.take().or_else(|| thread.effort.clone());
    if summary.host.is_none() {
        summary.host = thread.originator.as_deref().map(codex_host);
    }
}

fn has_ended(app_dir: Option<&Path>, session_id: &str) -> Option<bool> {
    let record = app_dir.and_then(|dir| session_records::read(dir, session_id))?;
    if record.has_ended() {
        return Some(true);
    }
    record.live_pid().map(|_| false)
}

fn left_registry(
    agent_dirs: &[PathBuf],
    summary: &AgentSessionSummary,
    now: i64,
    live: &mut Option<HashSet<String>>,
) -> bool {
    let registries: Vec<PathBuf> = agent_dirs.iter().map(|dir| dir.join("sessions")).collect();
    now - summary.updated_at > REGISTRY_GRACE_MS
        && (live.is_some() || registries.iter().any(|registry| registry.is_dir()))
        && !live
            .get_or_insert_with(|| registries.iter().flat_map(|registry| running_sessions_in(registry).into_keys()).collect())
            .contains(&summary.session_id)
}

type SessionFile = (&'static str, PathBuf, i64);

fn recent_session_files(home_dir: &Path, local: bool, now: i64, window_ms: i64, threads: &[Thread]) -> Vec<SessionFile> {
    let mut files = session_files::recent_session_files_for(home_dir, local, now, window_ms);
    let mut seen: HashSet<PathBuf> = files.iter().map(|(_, path, _)| path.clone()).collect();
    for path in threads.iter().filter_map(|thread| thread.rollout.clone()) {
        if !seen.insert(path.clone()) {
            continue;
        }
        if let Some(modified) = session_files::modified_ms(&path, None).filter(|modified| now - modified <= window_ms) {
            files.push(("codex", path, modified));
        }
    }
    files
}

struct CachedSession {
    stamp: (u64, Option<SystemTime>),
    summary: AgentSessionSummary,
    state: TurnState,
    head: SessionHead,
    last_seen_ms: i64,
}

#[derive(Clone, Default)]
struct SessionHead {
    first_prompt: Option<String>,
    first_cwd: Option<String>,
}

struct SessionCache {
    sessions: Option<HashMap<PathBuf, CachedSession>>,
    #[cfg(test)]
    head_scans: usize,
}

impl SessionCache {
    const fn new() -> Self {
        Self {
            sessions: None,
            #[cfg(test)]
            head_scans: 0,
        }
    }

    fn summary(
        &mut self,
        provider: &'static str,
        path: &Path,
        modified: i64,
        codex_index: Option<&str>,
        now: i64,
    ) -> Option<(AgentSessionSummary, TurnState)> {
        let metadata = fs::metadata(path).ok()?;
        let stamp = (metadata.len(), metadata.modified().ok());
        let sessions = self.sessions.get_or_insert_with(HashMap::new);
        if let Some(cached) = sessions.get(path).filter(|cached| cached.stamp == stamp) {
            let mut summary = cached.summary.clone();
            if provider == "codex" {
                if let Some(name) =
                    codex_index.and_then(|index| codex_thread_name(index, &summary.session_id))
                {
                    summary.title = Some(name);
                    summary.title_source = Some(TITLE_FROM_AGENT);
                }
            }
            return Some((summary, cached.state));
        }

        let cached_entry = sessions.get(path);
        let known_turn_start = cached_entry.map(|cached| (cached.state, cached.summary.turn_started_at));
        let known_prompt = cached_entry.and_then(|cached| cached.summary.last_prompt.clone());
        let known_mode = cached_entry.and_then(|cached| cached.summary.permission_mode);
        let known_rename = cached_entry
            .filter(|cached| cached.summary.title_source == Some(TITLE_FROM_RENAME))
            .and_then(|cached| cached.summary.title.clone());
        let known_head = cached_entry
            .filter(|cached| {
                metadata.len() >= cached.stamp.0
                    && (cached.head.first_prompt.is_some() || cached.stamp.0 >= HEAD_BYTES)
            })
            .map(|cached| cached.head.clone());
        let tail = read_tail(path)?;
        let mut host = None;
        let (mut parsed, session_id, cwd) = if provider == "codex" {
            let first_line = read_first_line(path)?;
            let (id, cwd) = parse_codex_meta(&first_line)?;
            host = codex_originator(&first_line).map(|origin| codex_host(&origin));
            (parse_codex_tail(&tail), id, cwd)
        } else {
            let parsed = if provider == workbuddy::PROVIDER {
                workbuddy::parse_tail(&tail)
            } else {
                parse_claude_tail(&tail)
            };
            let id = parsed.session_id.clone().or_else(|| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().to_string())
            })?;
            (parsed, id, None)
        };
        let head = known_head.unwrap_or_else(|| {
            #[cfg(test)]
            {
                self.head_scans += 1;
            }
            scan_head(path, provider)
        });
        let cwd = cwd
            .or_else(|| head.first_cwd.clone())
            .or_else(|| parsed.cwd.take());
        let agent_title = match provider {
            "codex" => codex_index.and_then(|index| codex_thread_name(index, &session_id)),
            _ => parsed.title.take(),
        };
        let (title, title_source) = pick_title(
            parsed.custom_title.take().or(known_rename),
            agent_title,
            head.first_prompt.clone(),
            cwd.as_deref().and_then(folder_title),
        );

        let state = parsed.state;
        let active_turn = matches!(state, TurnState::Working | TurnState::AwaitingUser);
        let inherited_turn_start = known_turn_start
            .filter(|(prev_state, _)| !active_turn || matches!(prev_state, TurnState::Working | TurnState::AwaitingUser))
            .and_then(|(_, started)| started);
        let wider_turn_start = if parsed.turn_started_at.is_none()
            && inherited_turn_start.is_none()
            && active_turn
            && provider == "claudeCode"
            && metadata.len() > TAIL_BYTES
        {
            read_tail_bytes(path, TURN_START_TAIL_BYTES).and_then(|wider| claude_turn_started_at(&wider))
        } else {
            None
        };
        let fallback_turn_start = active_turn.then_some(parsed.earliest_turn_at).flatten();
        let turn_started_at = parsed
            .turn_started_at
            .or(inherited_turn_start)
            .or(wider_turn_start)
            .or(fallback_turn_start);
        let mut summary = summary_from(provider, session_id, cwd, title, parsed, modified);
        summary.title_source = title_source;
        summary.turn_started_at = turn_started_at;
        summary.last_prompt = summary.last_prompt.take().or(known_prompt);
        summary.permission_mode = summary.permission_mode.or(known_mode);
        summary.host = host;
        sessions.insert(
            path.to_path_buf(),
            CachedSession {
                stamp,
                summary: summary.clone(),
                state,
                head,
                last_seen_ms: now,
            },
        );
        Some((summary, state))
    }

    fn prune(
        &mut self,
        home_dir: &Path,
        scanned: &HashSet<PathBuf>,
        listed: &[AgentSessionSummary],
        now: i64,
        window_start: i64,
    ) {
        let Some(sessions) = &mut self.sessions else {
            return;
        };
        for (path, cached) in sessions.iter_mut() {
            if cached.last_seen_ms > now {
                cached.last_seen_ms = now;
            }
            if path.starts_with(home_dir)
                && listed
                    .iter()
                    .any(|session| session.session_id == cached.summary.session_id)
            {
                cached.last_seen_ms = now;
            }
        }
        sessions.retain(|path, cached| {
            let before_window = cached
                .stamp
                .1
                .and_then(system_time_to_unix_millis)
                .is_some_and(|modified| modified < window_start);
            let in_scan = !path.starts_with(home_dir) || scanned.contains(path) || before_window;
            in_scan && now.saturating_sub(cached.last_seen_ms) <= SESSION_CACHE_TTL_MS
        });
        if sessions.len() > MAX_CACHED_SESSIONS {
            let mut order: Vec<(PathBuf, i64)> = sessions
                .iter()
                .map(|(path, cached)| (path.clone(), cached.last_seen_ms))
                .collect();
            order.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(&right.0)));
            for (path, _) in order.into_iter().take(sessions.len() - MAX_CACHED_SESSIONS) {
                sessions.remove(&path);
            }
        }
    }
}

pub const TITLE_FROM_RENAME: &str = "rename";
pub const TITLE_FROM_AGENT: &str = "agent";

pub fn pick_title(
    renamed: Option<String>,
    agent: Option<String>,
    first_prompt: Option<String>,
    folder: Option<String>,
) -> (Option<String>, Option<&'static str>) {
    [
        (renamed, TITLE_FROM_RENAME),
        (agent, TITLE_FROM_AGENT),
        (first_prompt, "prompt"),
        (folder, "folder"),
    ]
    .into_iter()
    .find_map(|(title, source)| title.map(|title| (Some(title), Some(source))))
    .unwrap_or((None, None))
}

fn summary_from(
    provider: &'static str,
    session_id: String,
    cwd: Option<String>,
    title: Option<String>,
    parsed: SessionTail,
    updated_at: i64,
) -> AgentSessionSummary {
    AgentSessionSummary {
        provider,
        session_id,
        cwd,
        title,
        title_source: None,
        model: parsed.model,
        effort: parsed.effort,
        phase: "completed",
        last_message: parsed.last_message,
        reply_marker: parsed.reply_marker,
        reply_asks: parsed.reply_asks,
        updated_at,
        host: None,
        turn_started_at: None,
        last_prompt: parsed.last_prompt,
        current_tool: parsed.current_tool,
        permission_mode: parsed.permission_mode,
        subagents: parsed.subagents,
        background_tasks: parsed.background_tasks,
        compacting: false,
        todos: parsed.todos,
        closed: false,
        context_tokens: parsed.context_tokens,
        context_percent: parsed.context_percent,
        remote_host: None,
        parent_id: None,
        failure_reason: parsed.failure_reason,
    }
}

fn scan_head(path: &Path, provider: &str) -> SessionHead {
    let mut head = SessionHead::default();
    let Ok(file) = File::open(path) else {
        return head;
    };
    let is_codex = provider == "codex";
    let prompt_in_line = match provider {
        "codex" => codex_user_prompt,
        workbuddy::PROVIDER => workbuddy::user_query,
        _ => user_prompt_in_record,
    };
    for line in BufReader::new(file.take(HEAD_BYTES))
        .split(b'\n')
        .map_while(Result::ok)
    {
        let line = String::from_utf8_lossy(&line);
        if head.first_cwd.is_none() && !is_codex {
            head.first_cwd = record_cwd(&line);
        }
        if head.first_prompt.is_none() {
            head.first_prompt = prompt_in_line(&line);
        }
        if head.first_prompt.is_some() && (is_codex || head.first_cwd.is_some()) {
            break;
        }
    }
    head
}

fn read_first_line(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut line = Vec::new();
    BufReader::new(file.take(HEAD_BYTES))
        .read_until(b'\n', &mut line)
        .ok()?;
    Some(String::from_utf8_lossy(&line).into_owned())
}

pub fn cached_permission_mode(provider: &str, session_id: &str) -> Option<&'static str> {
    let cache = SESSION_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .sessions
        .as_ref()?
        .values()
        .filter(|cached| cached.summary.provider == provider && cached.summary.session_id == session_id)
        .max_by_key(|cached| cached.last_seen_ms)
        .and_then(|cached| cached.summary.permission_mode)
}

pub fn read_tail(path: &Path) -> Option<String> {
    read_tail_bytes(path, TAIL_BYTES)
}

fn read_tail_bytes(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    if start > 0 {
        let first_newline = bytes.iter().position(|&byte| byte == b'\n')?;
        bytes.drain(..=first_newline);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_summary(id: &str) -> AgentSessionSummary {
        summary_from("claudeCode", id.to_string(), None, None, SessionTail::default(), 0)
    }

    fn insert_cached(cache: &mut SessionCache, path: PathBuf, id: &str, last_seen_ms: i64) {
        cache.sessions.get_or_insert_with(HashMap::new).insert(
            path,
            CachedSession {
                stamp: (1, None),
                summary: fake_summary(id),
                state: TurnState::Done,
                head: SessionHead::default(),
                last_seen_ms,
            },
        );
    }

    #[test]
    fn session_cache_prunes_deleted_local_unlisted_and_stale_remote_entries() {
        let mut cache = SessionCache::new();
        let home = PathBuf::from("/local/home");
        let remote = PathBuf::from("/app/remote-sessions/devbox");
        let top_path = home.join("top.jsonl");
        let extra_path = home.join("extra.jsonl");
        let deleted_path = home.join("deleted.jsonl");
        let remote_path = remote.join("ssh.jsonl");

        let t0 = 1_000_000;
        insert_cached(&mut cache, top_path.clone(), "top", t0);
        insert_cached(&mut cache, extra_path.clone(), "extra", t0);
        insert_cached(&mut cache, deleted_path.clone(), "deleted", t0);
        insert_cached(&mut cache, remote_path.clone(), "ssh", t0);

        let scanned = HashSet::from([top_path.clone(), extra_path.clone()]);
        let listed = vec![fake_summary("top")];

        cache.prune(&home, &scanned, &listed, t0 + 5_000, 0);
        let map = cache.sessions.as_ref().expect("cache map");
        assert!(!map.contains_key(&deleted_path));
        assert!(map.contains_key(&top_path));
        assert!(map.contains_key(&extra_path));
        assert!(map.contains_key(&remote_path));

        cache.prune(&home, &scanned, &listed, t0 + SESSION_CACHE_TTL_MS + 1, 0);
        let map = cache.sessions.as_ref().expect("cache map");
        assert!(map.contains_key(&top_path));
        assert!(!map.contains_key(&extra_path));
        assert!(!map.contains_key(&remote_path));
    }

    #[test]
    fn a_shorter_scan_keeps_entries_that_only_fell_outside_its_window() {
        let mut cache = SessionCache::new();
        let home = PathBuf::from("/local/home");
        let hour = 60 * 60 * 1000;
        let now = 50 * hour;
        let at = |ms: i64| SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(ms as u64);
        for (name, modified) in [("older.jsonl", now - 5 * hour), ("gone.jsonl", now - hour / 6)] {
            insert_cached(&mut cache, home.join(name), name, now);
            if let Some(cached) = cache.sessions.as_mut().and_then(|map| map.get_mut(&home.join(name))) {
                cached.stamp = (1, Some(at(modified)));
            }
        }
        cache.prune(&home, &HashSet::new(), &[], now, now - 2 * hour);
        let map = cache.sessions.as_ref().expect("cache map");
        assert!(map.contains_key(&home.join("older.jsonl")), "a 2 h scan must not evict what a 24 h scan cached");
        assert!(!map.contains_key(&home.join("gone.jsonl")));
    }

    #[test]
    fn session_cache_evicts_oldest_entries_above_capacity() {
        let mut cache = SessionCache::new();
        let home = PathBuf::from("/local/home");
        let mut scanned = HashSet::new();
        for index in 0..(MAX_CACHED_SESSIONS + 10) {
            let path = home.join(format!("s-{index:03}.jsonl"));
            scanned.insert(path.clone());
            insert_cached(&mut cache, path, &format!("s-{index:03}"), index as i64 + 1);
        }
        cache.prune(&home, &scanned, &[], (MAX_CACHED_SESSIONS + 20) as i64, 0);
        let map = cache.sessions.as_ref().expect("cache map");
        assert_eq!(map.len(), MAX_CACHED_SESSIONS);
        assert!(!map.contains_key(&home.join("s-000.jsonl")));
        assert!(!map.contains_key(&home.join("s-009.jsonl")));
        assert!(map.contains_key(&home.join("s-010.jsonl")));
    }

    #[test]
    fn reuses_four_mb_head_when_appending_and_rescans_when_truncated() {
        let dir = std::env::temp_dir().join(format!("fuyu-session-head-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.jsonl");
        let pad = "a".repeat(1024);
        let line = format!(r#"{{"type":"assistant","sessionId":"s1","message":{{"stop_reason":"end_turn","content":[{{"type":"text","text":"{pad}"}}]}}}}"#);
        let count = (HEAD_BYTES as usize / (line.len() + 1)) + 2;
        let mut body = String::with_capacity(count * (line.len() + 1));
        for _ in 0..count {
            body.push_str(&line);
            body.push('\n');
        }
        fs::write(&path, &body).unwrap();
        let mut cache = SessionCache::new();
        let t0 = 1_770_000_000_000;
        let first = cache.summary("claudeCode", &path, t0, None, t0).unwrap();
        assert_eq!(first.0.title, None);
        assert_eq!(cache.head_scans, 1);

        body.push_str(&line);
        body.push('\n');
        fs::write(&path, &body).unwrap();
        let second = cache.summary("claudeCode", &path, t0 + 1_000, None, t0 + 1_000).unwrap();
        assert_eq!(second.0.title, None);
        assert_eq!(cache.head_scans, 1, "appending past 4 MB must not rescan the head");

        let user = r#"{"type":"user","sessionId":"s1","message":{"role":"user","content":"new prompt after rewrite"}}"#;
        fs::write(&path, format!("{user}\n")).unwrap();
        let rewritten = cache.summary("claudeCode", &path, t0 + 2_000, None, t0 + 2_000).unwrap();
        assert_eq!(rewritten.0.title.as_deref(), Some("new prompt after rewrite"));
        assert_eq!(cache.head_scans, 2, "truncating and rewriting must rescan the head");
        fs::remove_dir_all(&dir).ok();
    }
}
