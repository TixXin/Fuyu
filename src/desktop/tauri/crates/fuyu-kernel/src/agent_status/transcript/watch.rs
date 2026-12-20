#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::super::host::{dirs, HostServiceError};
use super::{
    line_parser::{LineOutcome, LineParser, TurnEnd},
    locate::{self, LocatedTranscript},
    paging,
    stream::{self, StreamRelay, TranscriptStreamEvent, HOST_STREAM_EVENT},
    watch_tail::{capture_file_identity, compute_initial_offset, poll_tail_steps, verify_same_file, TailState},
    TranscriptAppended, TranscriptBlock, TranscriptWatchEntry, DEFAULT_LIMIT,
};
use crate::agent_status::env::windows_home_dir;

pub(super) const HOST_APPENDED_EVENT: &str = "agents.transcript.appended";
const MAX_SUBSCRIPTIONS: usize = 32;
pub(super) const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(50);
pub(super) const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const ACTIVE_HOLD_DURATION: Duration = Duration::from_secs(5);
const LOCATE_BACKOFF_INITIAL: Duration = Duration::from_secs(1);
const LOCATE_BACKOFF_MAX: Duration = Duration::from_secs(30);
#[cfg(not(test))]
const PANIC_RESTART_INITIAL: Duration = Duration::from_millis(500);
#[cfg(not(test))]
const PANIC_RESTART_MAX: Duration = Duration::from_secs(8);

type SubKey = (String, String);

#[derive(Clone, PartialEq, Eq)]
struct FileStamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

#[derive(Default)]
struct TailSession {
    located: Option<LocatedTranscript>,
    stamp: Option<FileStamp>,
    last_seq: u64,
    tail: Option<TailState>,
    stream: Option<StreamRelay>,
    locate_misses: u32,
    next_locate_at: Option<Instant>,
}

pub(super) struct PollBatch {
    pub(super) streams: Vec<TranscriptStreamEvent>,
    pub(super) appended: Vec<TranscriptAppended>,
}

struct WatcherHandle {
    id: u64,
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    thread: thread::Thread,
}

#[derive(Default)]
struct WatchState {
    by_connection: HashMap<u64, HashMap<SubKey, Option<u64>>>,
    hooked: HashSet<u64>,
    watcher: Option<WatcherHandle>,
    active_until: Option<Instant>,
    next_watcher_id: u64,
    consecutive_panics: u32,
}

struct AliveGuard {
    id: u64,
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        if self.stop.load(Ordering::SeqCst) {
            return;
        }
        with_state(|state| {
            let is_current = state.watcher.as_ref().is_some_and(|handle| handle.id == self.id);
            if !is_current {
                return;
            }
            state.watcher = None;
            if state.by_connection.is_empty() {
                return;
            }
            let delay = panic_restart_delay(state.consecutive_panics);
            state.consecutive_panics = state.consecutive_panics.saturating_add(1);
            start_watcher_with_delay(state, delay);
        });
    }
}

#[cfg(test)]
fn panic_restart_delay(_panics: u32) -> Duration {
    Duration::from_millis(20)
}

#[cfg(not(test))]
fn panic_restart_delay(panics: u32) -> Duration {
    let shift = panics.min(4);
    PANIC_RESTART_INITIAL
        .saturating_mul(1u32 << shift)
        .min(PANIC_RESTART_MAX)
}

fn locate_backoff(misses: u32) -> Duration {
    let shift = misses.min(5);
    LOCATE_BACKOFF_INITIAL
        .saturating_mul(1u32 << shift)
        .min(LOCATE_BACKOFF_MAX)
}

static STATE: Mutex<Option<WatchState>> = Mutex::new(None);
static TAILS: Mutex<Option<HashMap<SubKey, TailSession>>> = Mutex::new(None);
static EPOCH: AtomicU64 = AtomicU64::new(1);
static STREAM_NONCE: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
static LAST_WATCHER_ALIVE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
#[cfg(test)]
static INJECT_PANIC_ONCE: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
static LOCATE_CALLS_FOR_TEST: AtomicU64 = AtomicU64::new(0);

pub(super) fn subscription_epoch(provider: &str, session_id: &str) -> Option<u64> {
    let key = (provider.to_string(), session_id.to_string());
    let watched = with_state(|state| state.by_connection.values().any(|map| map.contains_key(&key)));
    watched.then(|| EPOCH.load(Ordering::SeqCst))
}

fn with_state<T>(f: impl FnOnce(&mut WatchState) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let state = guard.get_or_insert_with(WatchState::default);
    f(state)
}

fn with_tails<T>(f: impl FnOnce(&mut HashMap<SubKey, TailSession>) -> T) -> T {
    let mut guard = TAILS.lock().unwrap_or_else(PoisonError::into_inner);
    let tails = guard.get_or_insert_with(HashMap::new);
    f(tails)
}

pub fn set_subscriptions(
    connection_id: u64,
    entries: Vec<TranscriptWatchEntry>,
) -> Result<(u32, bool), HostServiceError> {
    if entries.len() > MAX_SUBSCRIPTIONS {
        return Err(HostServiceError::bad_params(
            "agents.transcript.watch",
            format!("at most {MAX_SUBSCRIPTIONS} transcript subscriptions are allowed"),
        ));
    }
    let mut next_for_conn = HashMap::new();
    for entry in entries {
        if entry.provider.trim().is_empty() || !locate::valid_session_id(&entry.session_id) {
            return Err(HostServiceError::bad_params(
                "agents.transcript.watch",
                "each subscription requires a non-empty provider and valid sessionId",
            ));
        }
        let cursor = match entry.cursor.as_deref() {
            Some(raw) if !raw.is_empty() => Some(
                raw.parse::<u64>()
                    .map_err(|_| HostServiceError::bad_params("agents.transcript.watch", "cursor must be a non-negative integer string"))?,
            ),
            _ => None,
        };
        next_for_conn.insert((entry.provider, entry.session_id), cursor);
    }
    let mut result = (0u32, false);
    let mut merged = HashMap::new();
    EPOCH.fetch_add(1, Ordering::SeqCst);
    with_state(|state| {
        if next_for_conn.is_empty() {
            state.by_connection.remove(&connection_id);
        } else {
            state.by_connection.insert(connection_id, next_for_conn);
        }
        let needs_hook = !state.by_connection.is_empty() && state.hooked.insert(connection_id);
        merged = merged_keys(state);
        if merged.is_empty() {
            state.active_until = None;
            stop_watcher(state);
        } else {
            state.active_until = Some(Instant::now() + ACTIVE_HOLD_DURATION);
            let needs_start = state
                .watcher
                .as_ref()
                .is_none_or(|handle| !handle.alive.load(Ordering::SeqCst));
            if needs_start {
                state.watcher = None;
                state.consecutive_panics = 0;
                start_watcher_with_delay(state, Duration::ZERO);
            } else if let Some(handle) = &state.watcher {
                handle.thread.unpark();
            }
        }
        result = (u32::try_from(merged.len()).unwrap_or(u32::MAX), needs_hook);
    });
    with_tails(|tails| {
        tails.retain(|key, _| merged.contains_key(key));
        for (key, cursor) in &merged {
            let session = tails.entry(key.clone()).or_default();
            session.locate_misses = 0;
            session.next_locate_at = None;
            if let Some(c) = cursor {
                if session.last_seq == 0 {
                    session.last_seq = *c;
                }
            }
        }
    });
    Ok(result)
}

pub fn on_connection_gone(connection_id: u64) {
    EPOCH.fetch_add(1, Ordering::SeqCst);
    let mut merged = HashMap::new();
    with_state(|state| {
        state.by_connection.remove(&connection_id);
        state.hooked.remove(&connection_id);
        merged = merged_keys(state);
        if merged.is_empty() {
            state.active_until = None;
            stop_watcher(state);
        }
    });
    with_tails(|tails| {
        tails.retain(|key, _| merged.contains_key(key));
    });
}

fn merged_keys(state: &WatchState) -> HashMap<SubKey, Option<u64>> {
    let mut merged: HashMap<SubKey, Option<u64>> = HashMap::new();
    for map in state.by_connection.values() {
        for (key, cursor) in map {
            merged
                .entry(key.clone())
                .and_modify(|existing| match (*existing, *cursor) {
                    (Some(a), Some(b)) => *existing = Some(a.min(b)),
                    (None, Some(b)) => *existing = Some(b),
                    _ => {}
                })
                .or_insert(*cursor);
        }
    }
    merged
}

fn start_watcher_with_delay(state: &mut WatchState, start_delay: Duration) {
    state.next_watcher_id = state.next_watcher_id.wrapping_add(1).max(1);
    let id = state.next_watcher_id;
    let stop = Arc::new(AtomicBool::new(false));
    let alive = Arc::new(AtomicBool::new(true));
    let stop_flag = Arc::clone(&stop);
    let alive_flag = Arc::clone(&alive);
    let handle = thread::Builder::new()
        .name("fuyu-transcript-watch".to_string())
        .spawn(move || watch_loop(id, stop_flag, alive_flag, start_delay));
    if let Ok(join) = handle {
        #[cfg(test)]
        {
            *LAST_WATCHER_ALIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&alive));
        }
        state.watcher = Some(WatcherHandle {
            id,
            stop,
            alive,
            thread: join.thread().clone(),
        });
    } else {
        alive.store(false, Ordering::SeqCst);
    }
}

fn stop_watcher(state: &mut WatchState) {
    state.consecutive_panics = 0;
    if let Some(handle) = state.watcher.take() {
        handle.stop.store(true, Ordering::SeqCst);
        handle.thread.unpark();
        let _ = &handle.alive;
    }
}

pub(super) fn current_poll_interval(now: Instant) -> Duration {
    let active = with_state(|state| state.active_until.is_some_and(|until| now < until));
    if active {
        ACTIVE_POLL_INTERVAL
    } else {
        IDLE_POLL_INTERVAL
    }
}

fn note_activity(now: Instant) {
    with_state(|state| {
        if !state.by_connection.is_empty() {
            state.active_until = Some(now + ACTIVE_HOLD_DURATION);
        }
    });
}

fn watch_loop(id: u64, stop: Arc<AtomicBool>, alive: Arc<AtomicBool>, start_delay: Duration) {
    let _guard = AliveGuard {
        id,
        stop: Arc::clone(&stop),
        alive,
    };
    if !start_delay.is_zero() && !stop.load(Ordering::SeqCst) {
        thread::park_timeout(start_delay);
    }
    while !stop.load(Ordering::SeqCst) {
        #[cfg(test)]
        if INJECT_PANIC_ONCE.swap(false, Ordering::SeqCst) {
            panic!("injected watcher panic for test");
        }
        if let (Ok(home_dir), Ok((_, agent_dir))) = (windows_home_dir(), dirs()) {
            let batch = poll_once_events(&home_dir, &agent_dir);
            for event in batch.streams {
                if let Ok(value) = serde_json::to_value(event) {
                    crate::agent_status::env::emit_to_plugin_host(HOST_STREAM_EVENT, value);
                }
            }
            for payload in batch.appended {
                if let Ok(value) = serde_json::to_value(payload) {
                    crate::agent_status::env::emit_to_plugin_host(HOST_APPENDED_EVENT, value);
                }
            }
        }
        with_state(|state| {
            if state.watcher.as_ref().is_some_and(|handle| handle.id == id) {
                state.consecutive_panics = 0;
            }
        });
        if stop.load(Ordering::SeqCst) {
            break;
        }
        thread::park_timeout(current_poll_interval(Instant::now()));
    }
}

#[cfg(test)]
pub(super) fn poll_once(home_dir: &Path, agent_dir: &Path) -> Vec<TranscriptAppended> {
    poll_once_events(home_dir, agent_dir).appended
}

pub(super) fn poll_once_events(home_dir: &Path, agent_dir: &Path) -> PollBatch {
    poll_once_events_at(home_dir, agent_dir, Instant::now())
}

pub(super) fn poll_once_events_at(home_dir: &Path, agent_dir: &Path, now: Instant) -> PollBatch {
    let keys: Vec<(SubKey, Option<u64>)> = with_state(|state| merged_keys(state).into_iter().collect());
    let sub_epoch = Some(EPOCH.load(Ordering::SeqCst));
    let now_ms = unix_now_ms();
    let mut streams = Vec::new();
    let mut appended = Vec::new();
    let mut activity = false;

    for (key, cursor) in keys {
        let mut session = with_tails(|tails| {
            let mut item = tails.remove(&key).unwrap_or_default();
            if let Some(c) = cursor {
                if item.last_seq == 0 {
                    item.last_seq = c;
                }
            }
            item
        });
        let changed = poll_session(home_dir, agent_dir, &key, &mut session, now, now_ms, sub_epoch, &mut streams, &mut appended);
        if changed {
            activity = true;
        }
        let still_watched = with_state(|state| state.by_connection.values().any(|map| map.contains_key(&key)));
        if still_watched {
            with_tails(|tails| {
                tails.entry(key).or_insert(session);
            });
        }
    }

    if activity {
        note_activity(now);
    }
    PollBatch { streams, appended }
}

#[expect(clippy::too_many_arguments, reason = "internal per-session poll helper passing borrowed accumulators")]
fn poll_session(
    home_dir: &Path,
    agent_dir: &Path,
    key: &SubKey,
    session: &mut TailSession,
    now: Instant,
    now_ms: u64,
    sub_epoch: Option<u64>,
    streams: &mut Vec<TranscriptStreamEvent>,
    appended: &mut Vec<TranscriptAppended>,
) -> bool {
    let located = match resolve_located(home_dir, agent_dir, key, session, now) {
        Some(found) => found,
        None => return false,
    };
    let Some((meta, stamp)) = file_meta_and_stamp(&located.path) else {
        session.located = None;
        session.tail = None;
        return false;
    };
    let file_len = stamp.len;
    let mut replaced = false;

    if let Some(tail) = session.tail.as_mut() {
        let same_path_and_len = tail.path == located.path && file_len >= tail.offset;
        if same_path_and_len {
            let at_eof_or_stalled = file_len == tail.offset || tail.stalled_at_len == Some(file_len);
            if at_eof_or_stalled && session.stamp.as_ref() == Some(&stamp) {
                return false;
            }
            if verify_same_file(tail, &meta) {
                if file_len == tail.offset {
                    tail.stalled_at_len = None;
                    session.stamp = Some(stamp);
                    return false;
                }
                let mut next_seq = session.last_seq;
                let mut outcomes = Vec::new();
                let Some(progressed) = poll_tail_steps(tail, file_len, now_ms, &mut next_seq, &mut outcomes) else {
                    return false;
                };
                if !progressed {
                    session.stamp = Some(stamp);
                    return false;
                }
                session.last_seq = session.last_seq.max(next_seq);
                let mut messages = Vec::new();
                for outcome in outcomes {
                    apply_stream_outcome(key, session, &outcome, now_ms, sub_epoch, streams);
                    if let Some(message) = outcome.message {
                        session.last_seq = session.last_seq.max(message.seq);
                        messages.push(message);
                    }
                }
                if let Some(tail) = session.tail.as_mut() {
                    tail.parser.set_seq(session.last_seq);
                }
                session.stamp = Some(stamp);
                if !messages.is_empty() {
                    let next_cursor = Some(messages.last().map_or(session.last_seq, |item| item.seq).to_string());
                    appended.push(TranscriptAppended {
                        provider: key.0.clone(),
                        session_id: key.1.clone(),
                        messages,
                        next_cursor,
                    });
                }
                return true;
            }
        }
        session.tail = None;
        session.stream = None;
        session.last_seq = 0;
        replaced = true;
    }

    if !replaced && session.stamp.as_ref() == Some(&stamp) {
        return false;
    }

    let initial = !replaced && session.stamp.is_none() && session.last_seq == 0;
    let prev_seq = session.last_seq;
    let window = if initial { paging::Window::Latest } else { paging::Window::After(prev_seq) };
    let Some(page) = paging::read_page(&located, window, if initial { 1 } else { DEFAULT_LIMIT }) else {
        return false;
    };
    let max_seq = if page.last_seq == 0 { prev_seq } else { page.last_seq };
    session.stamp = Some(stamp);
    session.last_seq = session.last_seq.max(max_seq);

    if let Some(mut parser) = LineParser::new(located.format, session.last_seq) {
        if let Some((offset, seed_text)) = compute_initial_offset(&located.path, file_len) {
            if let Some(identity) = capture_file_identity(&located.path, &meta) {
                parser.seed_from_tail(&seed_text);
                session.tail = Some(TailState {
                    path: located.path.clone(),
                    offset,
                    identity,
                    parser,
                    skipping_oversized_line: false,
                    stalled_at_len: None,
                });
            }
        }
    }

    if initial {
        return false;
    }
    let next_cursor = Some(page.messages.last().map_or(prev_seq, |item| item.seq).to_string());
    if !page.messages.is_empty() {
        for message in &page.messages {
            let outcome = LineOutcome {
                message: Some(message.clone()),
                turn_end: None,
            };
            apply_stream_outcome(key, session, &outcome, now_ms, sub_epoch, streams);
        }
        appended.push(TranscriptAppended {
            provider: key.0.clone(),
            session_id: key.1.clone(),
            messages: page.messages,
            next_cursor,
        });
        return true;
    }
    false
}

fn resolve_located(
    home_dir: &Path,
    agent_dir: &Path,
    key: &SubKey,
    session: &mut TailSession,
    now: Instant,
) -> Option<LocatedTranscript> {
    if let Some(existing) = &session.located {
        if existing.path.is_file() {
            session.locate_misses = 0;
            session.next_locate_at = None;
            return Some(existing.clone());
        }
        session.located = None;
        session.tail = None;
        session.stream = None;
    }
    if session.next_locate_at.is_some_and(|until| now < until) {
        return None;
    }
    #[cfg(test)]
    LOCATE_CALLS_FOR_TEST.fetch_add(1, Ordering::Relaxed);
    match locate::locate_transcript(home_dir, agent_dir, &key.0, &key.1) {
        Some(found) => {
            session.located = Some(found.clone());
            session.locate_misses = 0;
            session.next_locate_at = None;
            Some(found)
        }
        None => {
            let delay = locate_backoff(session.locate_misses);
            session.locate_misses = session.locate_misses.saturating_add(1);
            session.next_locate_at = Some(now + delay);
            None
        }
    }
}

fn apply_stream_outcome(
    key: &SubKey,
    session: &mut TailSession,
    outcome: &LineOutcome,
    now_ms: u64,
    sub_epoch: Option<u64>,
    streams: &mut Vec<TranscriptStreamEvent>,
) {
    if stream::has_active_pipe_stream(&key.0, &key.1) {
        session.stream = None;
        return;
    }
    if let Some(msg) = &outcome.message {
        match msg.role.as_str() {
            "user" => finish_session_stream(session, false, now_ms, sub_epoch, streams),
            "system" => {
                if msg.blocks.iter().any(|block| matches!(block, TranscriptBlock::Error { .. })) {
                    finish_session_stream(session, true, now_ms, sub_epoch, streams);
                }
            }
            "assistant" => {
                let thinking = join_thinking(&msg.blocks);
                let text = join_text(&msg.blocks);
                let has_tool_use = msg.blocks.iter().any(|block| matches!(block, TranscriptBlock::ToolUse { .. }));
                if thinking.is_some() || text.is_some() {
                    let needs_new = session.stream.as_ref().is_none_or(StreamRelay::is_finished);
                    if needs_new {
                        session.stream = Some(StreamRelay::new(&key.0, &key.1, next_tail_stream_id(&key.1)));
                    }
                    if let Some(relay) = session.stream.as_mut() {
                        streams.extend(relay.push_assistant_blocks(
                            &msg.id,
                            thinking.as_deref(),
                            text.as_deref(),
                            now_ms,
                            sub_epoch,
                        ));
                    }
                }
                if has_tool_use {
                    finish_session_stream(session, false, now_ms, sub_epoch, streams);
                }
            }
            _ => {}
        }
    }
    if let Some(end) = outcome.turn_end {
        finish_session_stream(session, end == TurnEnd::Abort, now_ms, sub_epoch, streams);
    }
}

fn finish_session_stream(
    session: &mut TailSession,
    abort: bool,
    now_ms: u64,
    sub_epoch: Option<u64>,
    streams: &mut Vec<TranscriptStreamEvent>,
) {
    if let Some(mut relay) = session.stream.take() {
        streams.extend(relay.finish_turn(abort, now_ms, sub_epoch));
    }
}

fn join_thinking(blocks: &[TranscriptBlock]) -> Option<String> {
    let parts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            TranscriptBlock::Thinking { summary } if !summary.trim().is_empty() => Some(summary.as_str()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn join_text(blocks: &[TranscriptBlock]) -> Option<String> {
    let parts: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            TranscriptBlock::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn next_tail_stream_id(session_id: &str) -> String {
    let nonce = STREAM_NONCE.fetch_add(1, Ordering::Relaxed);
    format!("{session_id}-tail-{nonce}")
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn file_meta_and_stamp(path: &Path) -> Option<(fs::Metadata, FileStamp)> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    let stamp = FileStamp {
        path: path.to_path_buf(),
        len: meta.len(),
        modified: meta.modified().ok(),
        #[cfg(unix)]
        dev: meta.dev(),
        #[cfg(unix)]
        ino: meta.ino(),
    };
    Some((meta, stamp))
}

#[cfg(test)]
static WATCH_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(super) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    WATCH_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
pub(super) fn is_watcher_running_for_test() -> bool {
    with_state(|state| state.watcher.is_some())
}

#[cfg(test)]
pub(super) fn current_watcher_id_for_test() -> Option<u64> {
    with_state(|state| state.watcher.as_ref().map(|handle| handle.id))
}

#[cfg(test)]
pub(super) fn inject_watcher_panic_for_test() {
    INJECT_PANIC_ONCE.store(true, Ordering::SeqCst);
    with_state(|state| {
        if let Some(handle) = &state.watcher {
            handle.thread.unpark();
        }
    });
}

#[cfg(test)]
pub(super) fn is_watcher_thread_alive_for_test() -> bool {
    LAST_WATCHER_ALIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::SeqCst))
}

#[cfg(test)]
pub(super) fn current_watcher_alive_flag_for_test() -> Option<Arc<AtomicBool>> {
    with_state(|state| state.watcher.as_ref().map(|handle| Arc::clone(&handle.alive)))
}

#[cfg(test)]
pub(super) fn set_active_until_for_test(until: Option<Instant>) {
    with_state(|state| {
        state.active_until = until;
    });
}

#[cfg(test)]
pub(super) fn take_bytes_read_for_test() -> u64 {
    super::watch_tail::take_bytes_read_for_test()
}

#[cfg(test)]
pub(super) fn take_locate_calls_for_test() -> u64 {
    LOCATE_CALLS_FOR_TEST.swap(0, Ordering::SeqCst)
}

#[cfg(test)]
pub(super) fn tracked_tail_count_for_test() -> usize {
    with_tails(|tails| tails.len())
}

#[cfg(test)]
pub(super) fn stop_watcher_for_test() {
    with_state(stop_watcher);
}

#[cfg(test)]
pub(super) fn reset_for_test() {
    INJECT_PANIC_ONCE.store(false, Ordering::SeqCst);
    with_state(|state| {
        stop_watcher(state);
        state.by_connection.clear();
        state.hooked.clear();
        state.active_until = None;
    });
    with_tails(|tails| tails.clear());
    super::watch_tail::reset_bytes_read_for_test();
    LOCATE_CALLS_FOR_TEST.store(0, Ordering::SeqCst);
}
