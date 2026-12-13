use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex, OnceLock, PoisonError,
};

use serde::{Deserialize, Serialize};

pub const SYSTEM_LOW_POWER_EVENT: &str = "system-low-power-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PowerMode {
    Normal,
    #[default]
    Smart,
    Saver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerRuntimeState {
    pub mode: PowerMode,
    pub active: bool,
}

impl Default for PowerRuntimeState {
    fn default() -> Self {
        Self { mode: PowerMode::Smart, active: false }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LowPowerPayload {
    pub low_power: bool,
}

type ChangeCallback = Arc<dyn Fn() + Send + Sync>;
type LowPowerEmit = Arc<dyn Fn(LowPowerPayload) + Send + Sync>;

struct Hooks {
    on_emit: LowPowerEmit,
    on_notify: ChangeCallback,
}

pub struct WakeGuard {
    id: u64,
}

impl Drop for WakeGuard {
    fn drop(&mut self) {
        let mut list = wakers().lock().unwrap_or_else(PoisonError::into_inner);
        list.retain(|(id, _)| *id != self.id);
    }
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();
static SYSTEM_LOW_POWER: AtomicBool = AtomicBool::new(false);
static RUNTIME: OnceLock<Mutex<PowerRuntimeState>> = OnceLock::new();
static WAKERS: OnceLock<Mutex<Vec<(u64, ChangeCallback)>>> = OnceLock::new();
static NEXT_WAKER_ID: AtomicU64 = AtomicU64::new(1);

fn runtime_slot() -> &'static Mutex<PowerRuntimeState> {
    RUNTIME.get_or_init(|| Mutex::new(PowerRuntimeState::default()))
}

fn wakers() -> &'static Mutex<Vec<(u64, ChangeCallback)>> {
    WAKERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn notify_watchers() {
    let callbacks: Vec<ChangeCallback> = wakers()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, callback)| callback.clone())
        .collect();
    for callback in callbacks {
        callback();
    }
    if let Some(hooks) = HOOKS.get() {
        (hooks.on_notify)();
    }
}

pub fn host_payload() -> serde_json::Value {
    let state = runtime_state();
    let mode = match state.mode {
        PowerMode::Normal => "normal",
        PowerMode::Smart => "smart",
        PowerMode::Saver => "saver",
    };
    serde_json::json!({ "mode": mode, "active": state.active })
}

pub fn on_change(callback: impl Fn() + Send + Sync + 'static) -> WakeGuard {
    let id = NEXT_WAKER_ID.fetch_add(1, Ordering::Relaxed);
    wakers()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((id, Arc::new(callback)));
    WakeGuard { id }
}

pub fn effective_mode(user_mode: PowerMode, system_low_power: bool) -> PowerMode {
    if system_low_power {
        PowerMode::Saver
    } else {
        user_mode
    }
}

fn on_low_power_change(low_power: bool) {
    SYSTEM_LOW_POWER.store(low_power, Ordering::SeqCst);
    notify_watchers();
    if let Some(hooks) = HOOKS.get() {
        (hooks.on_emit)(LowPowerPayload { low_power });
    }
}

pub fn init_with(
    on_emit: impl Fn(LowPowerPayload) + Send + Sync + 'static,
    on_notify: impl Fn() + Send + Sync + 'static,
) {
    let _ = HOOKS.set(Hooks {
        on_emit: Arc::new(on_emit),
        on_notify: Arc::new(on_notify),
    });
    let initial = fuyu_platform::platform::power::is_low_power_mode();
    SYSTEM_LOW_POWER.store(initial, Ordering::SeqCst);
    if let Err(error) = fuyu_platform::platform::power::watch_low_power_mode(on_low_power_change) {
        eprintln!("[power-mode] could not watch system low power mode: {error}");
    }
}

pub fn system_low_power() -> bool {
    SYSTEM_LOW_POWER.load(Ordering::SeqCst)
}

pub fn runtime_state() -> PowerRuntimeState {
    let guard = runtime_slot().lock().unwrap_or_else(PoisonError::into_inner);
    let mode = effective_mode(guard.mode, system_low_power());
    PowerRuntimeState { mode, active: guard.active }
}

pub fn apply_runtime(mode: PowerMode, active: bool) {
    let changed = {
        let mut guard = runtime_slot().lock().unwrap_or_else(PoisonError::into_inner);
        let next = PowerRuntimeState { mode, active };
        if *guard == next {
            false
        } else {
            *guard = next;
            true
        }
    };
    if changed {
        notify_watchers();
    }
}

pub fn read_system_low_power_mode() -> bool {
    let current = fuyu_platform::platform::power::is_low_power_mode();
    SYSTEM_LOW_POWER.store(current, Ordering::SeqCst);
    current
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    #[test]
    fn effective_mode_forces_saver_without_losing_user_choice() {
        assert_eq!(effective_mode(PowerMode::Normal, false), PowerMode::Normal);
        assert_eq!(effective_mode(PowerMode::Smart, false), PowerMode::Smart);
        assert_eq!(effective_mode(PowerMode::Normal, true), PowerMode::Saver);
        assert_eq!(effective_mode(PowerMode::Smart, true), PowerMode::Saver);
        assert_eq!(effective_mode(PowerMode::Saver, true), PowerMode::Saver);
    }

    #[test]
    fn runtime_state_notifies_registered_watchers_and_cleans_up_on_drop() {
        let hits = Arc::new(AtomicUsize::new(0));
        let counter = hits.clone();
        let guard = on_change(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        apply_runtime(PowerMode::Normal, false);
        apply_runtime(PowerMode::Smart, true);
        let after_changes = hits.load(Ordering::SeqCst);
        assert!(after_changes >= 1);
        assert!(runtime_state().active);
        drop(guard);
        apply_runtime(PowerMode::Saver, false);
        assert_eq!(hits.load(Ordering::SeqCst), after_changes);
    }
}
