use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, SystemTime},
};

use super::super::host::{dirs, HostServiceError};
use super::{locate, paging, TranscriptAppended, TranscriptWatchEntry, DEFAULT_LIMIT};
use crate::agent_status::env::windows_home_dir;

pub(super) const HOST_APPENDED_EVENT: &str = "agents.transcript.appended";
const MAX_SUBSCRIPTIONS: usize = 32;
const POLL_INTERVAL: Duration = Duration::from_millis(500);

type SubKey = (String, String);
type FileStamp = (PathBuf, u64, Option<SystemTime>);

#[derive(Default)]
struct TrackedSession {
    stamp: Option<FileStamp>,
    last_seq: u64,
}

struct WatcherHandle {
    stop: Arc<AtomicBool>,
    thread: thread::Thread,
}

#[derive(Default)]
struct WatchState {
    by_connection: HashMap<u64, HashMap<SubKey, Option<u64>>>,
    hooked: HashSet<u64>,
    tracked: HashMap<SubKey, TrackedSession>,
    watcher: Option<WatcherHandle>,
}

static STATE: Mutex<Option<WatchState>> = Mutex::new(None);
static EPOCH: AtomicU64 = AtomicU64::new(1);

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
    EPOCH.fetch_add(1, Ordering::SeqCst);
    with_state(|state| {
        if next_for_conn.is_empty() {
            state.by_connection.remove(&connection_id);
        } else {
            state.by_connection.insert(connection_id, next_for_conn);
        }
        let needs_hook = !state.by_connection.is_empty() && state.hooked.insert(connection_id);
        let merged = merged_keys(state);
        state.tracked.retain(|key, _| merged.contains_key(key));
        for (key, cursor) in &merged {
            let entry = state.tracked.entry(key.clone()).or_default();
            if let Some(c) = cursor {
                if entry.last_seq == 0 {
                    entry.last_seq = *c;
                }
            }
        }
        if merged.is_empty() {
            stop_watcher(state);
        } else if state.watcher.is_none() {
            start_watcher(state);
        }
        result = (u32::try_from(merged.len()).unwrap_or(u32::MAX), needs_hook);
    });
    Ok(result)
}

pub fn on_connection_gone(connection_id: u64) {
    EPOCH.fetch_add(1, Ordering::SeqCst);
    with_state(|state| {
        state.by_connection.remove(&connection_id);
        state.hooked.remove(&connection_id);
        let merged = merged_keys(state);
        state.tracked.retain(|key, _| merged.contains_key(key));
        if merged.is_empty() {
            stop_watcher(state);
        }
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
    let stop_flag = Arc::clone(&stop);
    let handle = thread::Builder::new()
        .name("fuyu-transcript-watch".to_string())
        .spawn(move || watch_loop(stop_flag));
    if let Ok(join) = handle {
        state.watcher = Some(WatcherHandle {
            stop,
            thread: join.thread().clone(),
        });
    }
}

fn stop_watcher(state: &mut WatchState) {
    if let Some(handle) = state.watcher.take() {
        handle.stop.store(true, Ordering::SeqCst);
        handle.thread.unpark();
    }
}

fn watch_loop(stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        if let (Ok(home_dir), Ok((_, agent_dir))) = (windows_home_dir(), dirs()) {
            let events = poll_once(&home_dir, &agent_dir);
            for payload in events {
                if let Ok(value) = serde_json::to_value(payload) {
                    crate::agent_status::env::emit_to_plugin_host(HOST_APPENDED_EVENT, value);
                }
            }
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        thread::park_timeout(POLL_INTERVAL);
    }
}

pub(super) fn poll_once(home_dir: &Path, agent_dir: &Path) -> Vec<TranscriptAppended> {
    let snapshot: Vec<(SubKey, Option<FileStamp>, u64)> = with_state(|state| {
        let keys = merged_keys(state);
        keys.into_keys()
            .map(|key| {
                let tracked = state.tracked.get(&key);
                (
                    key,
                    tracked.and_then(|item| item.stamp.clone()),
                    tracked.map(|item| item.last_seq).unwrap_or(0),
                )
            })
            .collect()
    });
    let mut updates = Vec::new();
    let mut emitted = Vec::new();
    for (key, prev_stamp, prev_seq) in snapshot {
        let Some(located) = locate::locate_transcript(home_dir, agent_dir, &key.0, &key.1) else {
            continue;
        };
        let Some(stamp) = file_stamp(&located.path) else {
            continue;
        };
        if prev_stamp.as_ref() == Some(&stamp) {
            continue;
        }
        let initial = prev_stamp.is_none() && prev_seq == 0;
        let window = if initial { paging::Window::Latest } else { paging::Window::After(prev_seq) };
        let Some(page) = paging::read_page(&located, window, if initial { 1 } else { DEFAULT_LIMIT }) else {
            continue;
        };
        let max_seq = if page.last_seq == 0 { prev_seq } else { page.last_seq };
        if initial {
            updates.push((key, stamp, max_seq));
            continue;
        }
        let next_cursor = Some(page.messages.last().map_or(prev_seq, |item| item.seq).to_string());
        let delta = page.messages;
        updates.push((key.clone(), stamp, max_seq));
        if !delta.is_empty() {
            emitted.push(TranscriptAppended {
                provider: key.0,
                session_id: key.1,
                messages: delta,
                next_cursor,
            });
        }
    }
    if !updates.is_empty() {
        with_state(|state| {
            for (key, stamp, max_seq) in updates {
                if let Some(tracked) = state.tracked.get_mut(&key) {
                    tracked.stamp = Some(stamp);
                    tracked.last_seq = tracked.last_seq.max(max_seq);
                }
            }
        });
    }
    emitted
}

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((path.to_path_buf(), meta.len(), meta.modified().ok()))
}

#[cfg(test)]
pub(super) fn is_watcher_running_for_test() -> bool {
    with_state(|state| state.watcher.is_some())
}

#[cfg(test)]
pub(super) fn reset_for_test() {
    with_state(|state| {
        stop_watcher(state);
        state.by_connection.clear();
        state.hooked.clear();
        state.tracked.clear();
    });
}
