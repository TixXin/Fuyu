use std::{
    collections::BTreeMap,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub(crate) const KEEP_AWAKE_CHANGED_EVENT: &str = "keep-awake-changed";
const MAX_MANUAL_MINUTES: u32 = 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeepAwakeLevel {
    Off,
    System,
    Display,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepAwakeSnapshot {
    pub active: bool,
    pub agent_active: bool,
    pub manual_active: bool,
    pub keep_display: bool,
    pub manual_expires_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginKeepAwakeSnapshot {
    pub(crate) active: bool,
    pub(crate) agent_active: bool,
    pub(crate) manual_active: bool,
    pub(crate) keep_display: bool,
    #[cfg_attr(test, ts(type = "number | null"))]
    pub(crate) manual_expires_at: Option<u64>,
    pub(crate) plugin_holders: usize,
    pub(crate) held_by_plugin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ManualLock {
    expires_at: Option<u64>,
}

pub(crate) trait AwakeBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String>;
}

struct PlatformBackend;

impl AwakeBackend for PlatformBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
        crate::platform::keep_awake::apply(level)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KeepAwakeCore {
    agent_active: bool,
    manual: Option<ManualLock>,
    plugin_holds: BTreeMap<String, bool>,
    keep_display: bool,
    applied: KeepAwakeLevel,
    stopped: bool,
    timer_started: bool,
}

impl Default for KeepAwakeCore {
    fn default() -> Self {
        Self {
            agent_active: false,
            manual: None,
            plugin_holds: BTreeMap::new(),
            keep_display: false,
            applied: KeepAwakeLevel::Off,
            stopped: false,
            timer_started: false,
        }
    }
}

impl KeepAwakeCore {
    fn prune_expired(&mut self, now_ms: u64) {
        if let Some(lock) = self.manual {
            if lock.expires_at.is_some_and(|deadline| deadline <= now_ms) {
                self.manual = None;
            }
        }
    }

    fn effective_level(&self, now_ms: u64) -> KeepAwakeLevel {
        let manual_live = self
            .manual
            .is_some_and(|lock| lock.expires_at.is_none_or(|deadline| deadline > now_ms));
        let plugin_live = !self.plugin_holds.is_empty();
        if !(self.agent_active || manual_live || plugin_live) {
            return KeepAwakeLevel::Off;
        }
        let plugin_display = self.plugin_holds.values().any(|&display| display);
        if self.keep_display || plugin_display {
            KeepAwakeLevel::Display
        } else {
            KeepAwakeLevel::System
        }
    }

    fn snapshot(&self, now_ms: u64) -> KeepAwakeSnapshot {
        let live_manual = self
            .manual
            .filter(|lock| lock.expires_at.is_none_or(|deadline| deadline > now_ms));
        let manual_active = live_manual.is_some();
        let plugin_live = !self.plugin_holds.is_empty();
        let plugin_display = self.plugin_holds.values().any(|&display| display);
        KeepAwakeSnapshot {
            active: self.agent_active || manual_active || plugin_live,
            agent_active: self.agent_active,
            manual_active,
            keep_display: self.keep_display || plugin_display,
            manual_expires_at: live_manual.and_then(|lock| lock.expires_at),
        }
    }

    fn plugin_snapshot(&self, now_ms: u64, plugin_id: Option<&str>) -> PluginKeepAwakeSnapshot {
        let base = self.snapshot(now_ms);
        PluginKeepAwakeSnapshot {
            active: base.active,
            agent_active: base.agent_active,
            manual_active: base.manual_active,
            keep_display: base.keep_display,
            manual_expires_at: base.manual_expires_at,
            plugin_holders: self.plugin_holds.len(),
            held_by_plugin: plugin_id.is_some_and(|id| self.plugin_holds.contains_key(id)),
        }
    }

    fn set_plugin_hold(
        &mut self,
        backend: &dyn AwakeBackend,
        plugin_id: &str,
        active: bool,
        keep_display: bool,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, PluginKeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        let prev_holders = self.plugin_holds.len();
        self.prune_expired(now_ms);
        if active {
            self.plugin_holds.insert(plugin_id.to_owned(), keep_display);
        } else {
            self.plugin_holds.remove(plugin_id);
        }
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        let next_plugin = self.plugin_snapshot(now_ms, Some(plugin_id));
        let changed = next_snapshot != prev_snapshot || self.plugin_holds.len() != prev_holders;
        Ok((next_snapshot, next_plugin, changed))
    }

    fn clear_plugin_holds(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Option<KeepAwakeSnapshot> {
        if self.plugin_holds.is_empty() {
            return None;
        }
        self.prune_expired(now_ms);
        self.plugin_holds.clear();
        let _ = self.commit(backend, now_ms);
        Some(self.snapshot(now_ms))
    }

    fn next_deadline(&self) -> Option<u64> {
        self.manual.and_then(|lock| lock.expires_at)
    }

    fn commit(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Result<(), String> {
        let next = self.effective_level(now_ms);
        if next != self.applied {
            backend.apply(next)?;
            self.applied = next;
        }
        Ok(())
    }

    fn set_policy(
        &mut self,
        backend: &dyn AwakeBackend,
        agent_active: bool,
        keep_display: bool,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        self.prune_expired(now_ms);
        self.agent_active = agent_active;
        self.keep_display = keep_display;
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        Ok((next_snapshot.clone(), next_snapshot != prev_snapshot))
    }

    fn set_manual(
        &mut self,
        backend: &dyn AwakeBackend,
        enabled: bool,
        duration_minutes: Option<u32>,
        now_ms: u64,
    ) -> Result<(KeepAwakeSnapshot, bool), String> {
        let prev_core = self.clone();
        let prev_snapshot = self.snapshot(now_ms);
        self.prune_expired(now_ms);
        self.manual = if enabled {
            let expires_at = match duration_minutes {
                Some(minutes) if minutes > 0 => {
                    let clamped = minutes.min(MAX_MANUAL_MINUTES) as u64;
                    Some(now_ms.saturating_add(clamped * 60_000))
                }
                _ => None,
            };
            Some(ManualLock { expires_at })
        } else {
            None
        };
        if let Err(error) = self.commit(backend, now_ms) {
            *self = prev_core;
            return Err(error);
        }
        let next_snapshot = self.snapshot(now_ms);
        Ok((next_snapshot.clone(), next_snapshot != prev_snapshot))
    }

    fn expire(&mut self, backend: &dyn AwakeBackend, now_ms: u64) -> Result<(KeepAwakeSnapshot, bool), String> {
        let had_manual = self.manual.is_some();
        let prev_applied = self.applied;
        self.prune_expired(now_ms);
        self.commit(backend, now_ms)?;
        let pruned = had_manual && self.manual.is_none();
        Ok((self.snapshot(now_ms), pruned || self.applied != prev_applied))
    }

    fn shutdown(&mut self, backend: &dyn AwakeBackend) {
        self.stopped = true;
        self.agent_active = false;
        self.manual = None;
        self.plugin_holds.clear();
        if self.applied != KeepAwakeLevel::Off {
            let _ = backend.apply(KeepAwakeLevel::Off);
            self.applied = KeepAwakeLevel::Off;
        }
    }
}

struct KeepAwakeState {
    core: Mutex<KeepAwakeCore>,
    wake: Condvar,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static STATE: OnceLock<KeepAwakeState> = OnceLock::new();

fn state() -> &'static KeepAwakeState {
    STATE.get_or_init(|| KeepAwakeState {
        core: Mutex::new(KeepAwakeCore::default()),
        wake: Condvar::new(),
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn emit_snapshot(snapshot: &KeepAwakeSnapshot) {
    if let Some(app) = APP.get() {
        let _ = app.emit(KEEP_AWAKE_CHANGED_EVENT, snapshot);
    }
    crate::plugin_kernel::system_control::notify_change("keepAwake");
}

fn ensure_timer_thread(core: &mut KeepAwakeCore) {
    if core.timer_started || core.next_deadline().is_none() {
        return;
    }
    core.timer_started = true;
    let _ = std::thread::Builder::new()
        .name("keep-awake-expiry".into())
        .spawn(|| {
            let shared = state();
            let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if guard.stopped {
                    return;
                }
                let Some(deadline) = guard.next_deadline() else {
                    guard = shared.wake.wait(guard).unwrap_or_else(PoisonError::into_inner);
                    continue;
                };
                let current = now_ms();
                if deadline <= current {
                    let result = guard.expire(&PlatformBackend, current);
                    if let Ok((snapshot, true)) = result {
                        drop(guard);
                        emit_snapshot(&snapshot);
                        guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
                    }
                    continue;
                }
                let wait_ms = deadline - current;
                let (next_guard, _) = shared
                    .wake
                    .wait_timeout(guard, Duration::from_millis(wait_ms))
                    .unwrap_or_else(PoisonError::into_inner);
                guard = next_guard;
            }
        });
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

pub(crate) fn shutdown() {
    if let Some(shared) = STATE.get() {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        guard.shutdown(&PlatformBackend);
        shared.wake.notify_all();
    }
}

pub(crate) fn plugin_snapshot(plugin_id: Option<&str>) -> PluginKeepAwakeSnapshot {
    let shared = state();
    let current = now_ms();
    let (base, snapshot, changed) = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        let (base, changed) = match guard.expire(&PlatformBackend, current) {
            Ok(outcome) => outcome,
            Err(_) => (guard.snapshot(current), false),
        };
        (base, guard.plugin_snapshot(current, plugin_id), changed)
    };
    if changed {
        emit_snapshot(&base);
    }
    snapshot
}

pub(crate) fn set_plugin_hold(
    plugin_id: &str,
    active: bool,
    keep_display: bool,
) -> Result<PluginKeepAwakeSnapshot, String> {
    let shared = state();
    let current = now_ms();
    let (base, snapshot, changed) = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = guard.set_plugin_hold(&PlatformBackend, plugin_id, active, keep_display, current)?;
        shared.wake.notify_all();
        outcome
    };
    if changed {
        emit_snapshot(&base);
    }
    Ok(snapshot)
}

pub(crate) fn release_plugin_hold(plugin_id: &str) {
    if STATE.get().is_none() {
        return;
    }
    let _ = set_plugin_hold(plugin_id, false, false);
}

pub(crate) fn release_all_plugin_holds() {
    let Some(shared) = STATE.get() else {
        return;
    };
    let current = now_ms();
    let snapshot = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        guard.clear_plugin_holds(&PlatformBackend, current)
    };
    if let Some(snapshot) = snapshot {
        emit_snapshot(&snapshot);
    }
}

#[tauri::command]
pub fn get_keep_awake_state() -> KeepAwakeSnapshot {
    let shared = state();
    let current = now_ms();
    let (snapshot, changed) = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.expire(&PlatformBackend, current) {
            Ok(outcome) => outcome,
            Err(_) => (guard.snapshot(current), false),
        }
    };
    if changed {
        emit_snapshot(&snapshot);
    }
    snapshot
}

#[tauri::command]
pub fn set_keep_awake_manual(
    enabled: bool,
    duration_minutes: Option<u32>,
) -> Result<KeepAwakeSnapshot, String> {
    let shared = state();
    let current = now_ms();
    let (snapshot, changed) = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = guard.set_manual(&PlatformBackend, enabled, duration_minutes, current)?;
        ensure_timer_thread(&mut guard);
        shared.wake.notify_all();
        outcome
    };
    if changed {
        emit_snapshot(&snapshot);
    }
    Ok(snapshot)
}

pub(crate) fn set_agent_policy(
    agent_active: bool,
    keep_display: bool,
) -> Result<KeepAwakeSnapshot, String> {
    let shared = state();
    let current = now_ms();
    let (snapshot, changed) = {
        let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
        let outcome = guard.set_policy(&PlatformBackend, agent_active, keep_display, current)?;
        shared.wake.notify_all();
        outcome
    };
    if changed {
        emit_snapshot(&snapshot);
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn set_keep_awake_policy(
    agent_active: bool,
    keep_display: bool,
) -> Result<KeepAwakeSnapshot, String> {
    set_agent_policy(agent_active, keep_display)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct MockBackend {
        calls: RefCell<Vec<KeepAwakeLevel>>,
        fail_next: RefCell<bool>,
    }

    impl MockBackend {
        fn new() -> Self {
            Self { calls: RefCell::new(Vec::new()), fail_next: RefCell::new(false) }
        }
    }

    impl AwakeBackend for MockBackend {
        fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
            if self.fail_next.replace(false) {
                return Err("mock failure".to_string());
            }
            self.calls.borrow_mut().push(level);
            Ok(())
        }
    }

    #[test]
    fn merges_agent_and_manual_locks_without_duplicate_os_calls() {
        let backend = MockBackend::new();
        let mut core = KeepAwakeCore::default();

        let (s1, changed) = core.set_policy(&backend, true, false, 1_000).unwrap();
        assert!(changed && s1.active && s1.agent_active && !s1.manual_active);

        let (s2, changed) = core.set_manual(&backend, true, None, 2_000).unwrap();
        assert!(changed && s2.active && s2.agent_active && s2.manual_active);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System]);

        let (s3, changed) = core.set_policy(&backend, false, false, 3_000).unwrap();
        assert!(changed && s3.active && !s3.agent_active && s3.manual_active);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System]);

        let (s4, changed) = core.set_manual(&backend, false, None, 4_000).unwrap();
        assert!(changed && !s4.active && !s4.manual_active);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off]);
    }

    #[test]
    fn expires_timed_manual_lock_while_respecting_agent_lock() {
        let backend = MockBackend::new();
        let mut core = KeepAwakeCore::default();

        let (s1, _) = core.set_manual(&backend, true, Some(30), 10_000).unwrap();
        assert_eq!(s1.manual_expires_at, Some(10_000 + 30 * 60_000));

        let (s2, changed) = core.expire(&backend, 10_000 + 30 * 60_000).unwrap();
        assert!(changed && !s2.active && !s2.manual_active && s2.manual_expires_at.is_none());
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off]);

        core.set_policy(&backend, true, false, 2_000_000).unwrap();
        core.set_manual(&backend, true, Some(60), 2_000_000).unwrap();
        let (s3, changed) = core.expire(&backend, 2_000_000 + 60 * 60_000).unwrap();
        assert!(changed && s3.active && s3.agent_active && !s3.manual_active);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::System, KeepAwakeLevel::Off, KeepAwakeLevel::System]);
    }

    #[test]
    fn switches_between_system_and_display_and_rolls_back_on_error() {
        let backend = MockBackend::new();
        let mut core = KeepAwakeCore::default();

        let (s1, _) = core.set_policy(&backend, false, true, 1_000).unwrap();
        assert!(!s1.active && s1.keep_display);
        assert!(backend.calls.borrow().is_empty());

        let (s2, _) = core.set_manual(&backend, true, None, 2_000).unwrap();
        assert!(s2.active && s2.keep_display);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::Display]);

        let (s3, _) = core.set_policy(&backend, false, false, 3_000).unwrap();
        assert!(s3.active && !s3.keep_display);
        assert_eq!(*backend.calls.borrow(), vec![KeepAwakeLevel::Display, KeepAwakeLevel::System]);

        *backend.fail_next.borrow_mut() = true;
        assert!(core.set_policy(&backend, false, true, 4_000).is_err());
        assert!(!core.snapshot(4_000).keep_display);

        core.shutdown(&backend);
        assert!(!core.snapshot(5_000).active);
        assert_eq!(backend.calls.borrow().last(), Some(&KeepAwakeLevel::Off));
    }
}
