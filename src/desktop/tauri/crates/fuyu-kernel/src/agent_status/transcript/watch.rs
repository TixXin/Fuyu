use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use super::super::host::{dirs, HostServiceError};
use super::{
    line_parser::{LineOutcome, LineParser, TurnEnd},
    locate::{self, LocatedTranscript},
    paging,
    stream::{self, StreamRelay, TranscriptStreamEvent, HOST_STREAM_EVENT},
    TranscriptAppended, TranscriptBlock, TranscriptWatchEntry, DEFAULT_LIMIT,
};
use crate::agent_status::env::windows_home_dir;

pub(super) const HOST_APPENDED_EVENT: &str = "agents.transcript.appended";
const MAX_SUBSCRIPTIONS: usize = 32;
pub(super) const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(50);
pub(super) const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const ACTIVE_HOLD_DURATION: Duration = Duration::from_secs(5);
const MAX_INCREMENTAL_BYTES: u64 = 4 * 1024 * 1024;
const SEED_TAIL_BYTES: u64 = 64 * 1024;

type SubKey = (String, String);
type FileStamp = (PathBuf, u64, Option<SystemTime>);

struct TailState {
    path: PathBuf,
    offset: u64,
    parser: LineParser,
}

#[derive(Default)]
struct TailSession {
    located: Option<LocatedTranscript>,
    stamp: Option<FileStamp>,
    last_seq: u64,
    tail: Option<TailState>,
    stream: Option<StreamRelay>,
}

pub(super) struct PollBatch {
    pub(super) streams: Vec<TranscriptStreamEvent>,
    pub(super) appended: Vec<TranscriptAppended>,
}

struct WatcherHandle {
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
}

struct AliveGuard(Arc<AtomicBool>);

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

static STATE: Mutex<Option<WatchState>> = Mutex::new(None);
static TAILS: Mutex<Option<HashMap<SubKey, TailSession>>> = Mutex::new(None);
static EPOCH: AtomicU64 = AtomicU64::new(1);
static STREAM_NONCE: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
static BYTES_READ_FOR_TEST: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
static LAST_WATCHER_ALIVE: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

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
            if let Some(handle) = &state.watcher {
                handle.thread.unpark();
            } else {
                start_watcher(state);
            }
        }
        result = (u32::try_from(merged.len()).unwrap_or(u32::MAX), needs_hook);
    });
    with_tails(|tails| {
        tails.retain(|key, _| merged.contains_key(key));
        for (key, cursor) in &merged {
            let session = tails.entry(key.clone()).or_default();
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

fn start_watcher(state: &mut WatchState) {
    let stop = Arc::new(AtomicBool::new(false));
    let alive = Arc::new(AtomicBool::new(true));
    let stop_flag = Arc::clone(&stop);
    let alive_flag = Arc::clone(&alive);
    let handle = thread::Builder::new()
        .name("fuyu-transcript-watch".to_string())
        .spawn(move || watch_loop(stop_flag, alive_flag));
    if let Ok(join) = handle {
        #[cfg(test)]
        {
            *LAST_WATCHER_ALIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&alive));
        }
        state.watcher = Some(WatcherHandle {
            stop,
            alive,
            thread: join.thread().clone(),
        });
    } else {
        alive.store(false, Ordering::SeqCst);
    }
}

fn stop_watcher(state: &mut WatchState) {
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

fn watch_loop(stop: Arc<AtomicBool>, alive: Arc<AtomicBool>) {
    let _guard = AliveGuard(alive);
    while !stop.load(Ordering::SeqCst) {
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
        let changed = poll_session(home_dir, agent_dir, &key, &mut session, now_ms, sub_epoch, &mut streams, &mut appended);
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
        note_activity(Instant::now());
    }
    PollBatch { streams, appended }
}

#[expect(clippy::too_many_arguments, reason = "internal per-session poll helper passing borrowed accumulators")]
fn poll_session(
    home_dir: &Path,
    agent_dir: &Path,
    key: &SubKey,
    session: &mut TailSession,
    now_ms: u64,
    sub_epoch: Option<u64>,
    streams: &mut Vec<TranscriptStreamEvent>,
    appended: &mut Vec<TranscriptAppended>,
) -> bool {
    let located = match resolve_located(home_dir, agent_dir, key, session) {
        Some(found) => found,
        None => return false,
    };
    let Some(stamp) = file_stamp(&located.path) else {
        session.located = None;
        session.tail = None;
        return false;
    };
    let file_len = stamp.1;

    if let Some(tail) = session.tail.as_mut() {
        if tail.path == located.path && file_len >= tail.offset {
            if file_len == tail.offset && session.stamp.as_ref() == Some(&stamp) {
                return false;
            }
            if file_len == tail.offset {
                session.stamp = Some(stamp);
                return false;
            }
            let Some((lines, consumed)) = read_incremental_lines(&tail.path, tail.offset, file_len) else {
                return false;
            };
            if consumed == 0 {
                return false;
            }
            tail.offset += consumed;
            let mut outcomes = Vec::with_capacity(lines.len());
            for line in lines {
                outcomes.push(tail.parser.feed_line(&line));
            }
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
        session.tail = None;
        session.stream = None;
    }

    if session.stamp.as_ref() == Some(&stamp) {
        return false;
    }

    let initial = session.stamp.is_none() && session.last_seq == 0;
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
            parser.seed_from_tail(&seed_text);
            session.tail = Some(TailState {
                path: located.path.clone(),
                offset,
                parser,
            });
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
) -> Option<LocatedTranscript> {
    if let Some(existing) = &session.located {
        if existing.path.is_file() {
            return Some(existing.clone());
        }
        session.located = None;
        session.tail = None;
    }
    let found = locate::locate_transcript(home_dir, agent_dir, &key.0, &key.1)?;
    session.located = Some(found.clone());
    Some(found)
}

fn read_incremental_lines(path: &Path, offset: u64, len: u64) -> Option<(Vec<String>, u64)> {
    let to_read = len.saturating_sub(offset).min(MAX_INCREMENTAL_BYTES);
    if to_read == 0 {
        return Some((Vec::new(), 0));
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(to_read).unwrap_or(0));
    file.take(to_read).read_to_end(&mut bytes).ok()?;
    #[cfg(test)]
    BYTES_READ_FOR_TEST.fetch_add(bytes.len() as u64, Ordering::Relaxed);

    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut consumed = 0usize;
    for (idx, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            let slice = strip_cr(&bytes[start..idx]);
            if !slice.is_empty() {
                lines.push(String::from_utf8_lossy(slice).into_owned());
            }
            start = idx + 1;
            consumed = start;
        }
    }
    if start < bytes.len() {
        let tail = strip_cr(&bytes[start..]);
        if let Ok(text) = std::str::from_utf8(tail) {
            let trimmed = text.trim();
            if !trimmed.is_empty() && serde_json::from_str::<Value>(trimmed).ok().is_some_and(|value| value.is_object()) {
                lines.push(text.to_string());
                consumed = bytes.len();
            }
        }
    }
    Some((lines, consumed as u64))
}

fn compute_initial_offset(path: &Path, len: u64) -> Option<(u64, String)> {
    if len == 0 {
        return Some((0, String::new()));
    }
    let start = len.saturating_sub(SEED_TAIL_BYTES);
    let to_read = len.saturating_sub(start);
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(to_read).unwrap_or(0));
    file.take(to_read).read_to_end(&mut bytes).ok()?;

    let actual_end = start + bytes.len() as u64;
    let offset = if bytes.ends_with(b"\n") {
        actual_end
    } else {
        let last_nl = bytes.iter().rposition(|byte| *byte == b'\n');
        let tail_start = last_nl.map_or(0, |pos| pos + 1);
        let tail = strip_cr(&bytes[tail_start..]);
        let complete = tail.iter().all(u8::is_ascii_whitespace)
            || std::str::from_utf8(tail)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(text.trim()).ok())
                .is_some_and(|value| value.is_object());
        if complete {
            actual_end
        } else {
            start + tail_start as u64
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let seed = if start > 0 {
        text.split_once('\n').map_or_else(String::new, |(_, rest)| rest.to_string())
    } else {
        text.into_owned()
    };
    Some((offset, seed))
}

fn strip_cr(slice: &[u8]) -> &[u8] {
    slice.strip_suffix(b"\r").unwrap_or(slice)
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

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((path.to_path_buf(), meta.len(), meta.modified().ok()))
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
pub(super) fn is_watcher_thread_alive_for_test() -> bool {
    LAST_WATCHER_ALIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::SeqCst))
}

#[cfg(test)]
pub(super) fn set_active_until_for_test(until: Option<Instant>) {
    with_state(|state| {
        state.active_until = until;
    });
}

#[cfg(test)]
pub(super) fn take_bytes_read_for_test() -> u64 {
    BYTES_READ_FOR_TEST.swap(0, Ordering::SeqCst)
}

#[cfg(test)]
pub(super) fn tracked_tail_count_for_test() -> usize {
    with_tails(|tails| tails.len())
}

#[cfg(test)]
pub(super) fn reset_for_test() {
    with_state(|state| {
        stop_watcher(state);
        state.by_connection.clear();
        state.hooked.clear();
        state.active_until = None;
    });
    with_tails(|tails| tails.clear());
    BYTES_READ_FOR_TEST.store(0, Ordering::SeqCst);
}
