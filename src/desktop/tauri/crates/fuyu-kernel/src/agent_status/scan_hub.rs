use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use super::{
    host,
    sessions::AgentSessionSummary,
    snapshot::current_unix_millis,
    subagents::{self, ListedSession},
};

const MAX_WINDOWS: usize = 4;

pub struct Scanned {
    pub window_ms: i64,
    pub at: i64,
    pub raw: Vec<AgentSessionSummary>,
    pub listed: Vec<ListedSession>,
}

pub struct Read {
    pub scanned: Arc<Scanned>,
    pub fresh: bool,
    pub changed: bool,
}

static HUB: Mutex<Vec<Arc<Scanned>>> = Mutex::new(Vec::new());
static GATE: Mutex<()> = Mutex::new(());

fn hub() -> MutexGuard<'static, Vec<Arc<Scanned>>> {
    HUB.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn cached(window_ms: i64, max_age_ms: i64) -> Option<Arc<Scanned>> {
    let now = current_unix_millis();
    hub().iter().find(|scanned| scanned.window_ms == window_ms && now.saturating_sub(scanned.at) <= max_age_ms).cloned()
}

fn scan_locked(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> Read {
    let raw = host::local_and_remote(home_dir, app_dir, agent_dir, window_ms);
    let now = current_unix_millis();
    let listed = subagents::with_subagents(home_dir, raw.clone(), now);
    let scanned = Arc::new(Scanned { window_ms, at: now, raw, listed });
    let mut slots = hub();
    let previous = slots.iter().position(|slot| slot.window_ms == window_ms).map(|index| slots.remove(index));
    let changed = previous.is_none_or(|previous| previous.listed != scanned.listed);
    slots.push(Arc::clone(&scanned));
    if slots.len() > MAX_WINDOWS {
        slots.remove(0);
    }
    Read { scanned, fresh: true, changed }
}

pub fn scan(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64) -> Read {
    let _gate = GATE.lock().unwrap_or_else(PoisonError::into_inner);
    scan_locked(home_dir, app_dir, agent_dir, window_ms)
}

pub fn read(home_dir: &Path, app_dir: &Path, agent_dir: &Path, window_ms: i64, max_age_ms: i64) -> Read {
    if let Some(scanned) = cached(window_ms, max_age_ms) {
        return Read { scanned, fresh: false, changed: false };
    }
    let _gate = GATE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(scanned) = cached(window_ms, max_age_ms) {
        return Read { scanned, fresh: false, changed: false };
    }
    scan_locked(home_dir, app_dir, agent_dir, window_ms)
}

pub fn clear() {
    hub().clear();
}

#[cfg(test)]
#[path = "scan_hub_tests.rs"]
mod tests;
