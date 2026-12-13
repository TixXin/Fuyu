use std::{
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tauri::{AppHandle, Emitter};

use fuyu_kernel::system::keep_awake::{AwakeBackend, KeepAwakeCore, KEEP_AWAKE_CHANGED_EVENT};
pub(crate) use fuyu_kernel::system::keep_awake::{KeepAwakeLevel, PluginKeepAwakeSnapshot};
pub use fuyu_kernel::system::keep_awake::KeepAwakeSnapshot;

struct PlatformBackend;

impl AwakeBackend for PlatformBackend {
    fn apply(&self, level: KeepAwakeLevel) -> Result<(), String> {
        crate::platform::keep_awake::apply(level)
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
    if core.timer_started() || core.next_deadline().is_none() {
        return;
    }
    core.mark_timer_started();
    let _ = std::thread::Builder::new()
        .name("keep-awake-expiry".into())
        .spawn(|| {
            let shared = state();
            let mut guard = shared.core.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if guard.is_stopped() {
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
