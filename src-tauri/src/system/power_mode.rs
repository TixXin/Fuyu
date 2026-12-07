use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Condvar, Mutex, OnceLock, PoisonError,
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub(crate) const SYSTEM_LOW_POWER_EVENT: &str = "system-low-power-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PowerMode {
    Normal,
    #[default]
    Smart,
    Saver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PowerRuntimeState {
    pub(crate) mode: PowerMode,
    pub(crate) active: bool,
}

impl Default for PowerRuntimeState {
    fn default() -> Self {
        Self { mode: PowerMode::Smart, active: false }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct LowPowerPayload {
    low_power: bool,
}

struct SharedState {
    runtime: PowerRuntimeState,
    epoch: u64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static SYSTEM_LOW_POWER: AtomicBool = AtomicBool::new(false);
static STATE: OnceLock<(Mutex<SharedState>, Condvar)> = OnceLock::new();

fn state_gate() -> &'static (Mutex<SharedState>, Condvar) {
    STATE.get_or_init(|| {
        (
            Mutex::new(SharedState { runtime: PowerRuntimeState::default(), epoch: 0 }),
            Condvar::new(),
        )
    })
}

pub(crate) fn effective_mode(user_mode: PowerMode, system_low_power: bool) -> PowerMode {
    if system_low_power {
        PowerMode::Saver
    } else {
        user_mode
    }
}

fn on_low_power_change(low_power: bool) {
    SYSTEM_LOW_POWER.store(low_power, Ordering::SeqCst);
    let (mutex, condvar) = state_gate();
    {
        let mut guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
        guard.epoch = guard.epoch.wrapping_add(1);
    }
    condvar.notify_all();
    if let Some(app) = APP.get() {
        let _ = app.emit(SYSTEM_LOW_POWER_EVENT, LowPowerPayload { low_power });
    }
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let initial = crate::platform::power::is_low_power_mode();
    SYSTEM_LOW_POWER.store(initial, Ordering::SeqCst);
    if let Err(error) = crate::platform::power::watch_low_power_mode(on_low_power_change) {
        eprintln!("[power-mode] could not watch system low power mode: {error}");
    }
}

pub(crate) fn system_low_power() -> bool {
    SYSTEM_LOW_POWER.load(Ordering::SeqCst)
}

#[expect(dead_code, reason = "read by device_events in the next D158 commit")]
pub(crate) fn runtime_state() -> PowerRuntimeState {
    let (mutex, _) = state_gate();
    let guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    let mode = effective_mode(guard.runtime.mode, system_low_power());
    PowerRuntimeState { mode, active: guard.runtime.active }
}

#[expect(dead_code, reason = "read by device_events in the next D158 commit")]
pub(crate) fn current_epoch() -> u64 {
    let (mutex, _) = state_gate();
    mutex.lock().unwrap_or_else(PoisonError::into_inner).epoch
}

#[expect(dead_code, reason = "read by device_events in the next D158 commit")]
pub(crate) fn wait_for_change(duration: Duration, seen_epoch: &mut u64) -> bool {
    let (mutex, condvar) = state_gate();
    let guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.epoch != *seen_epoch {
        *seen_epoch = guard.epoch;
        return true;
    }
    let (guard, _) = condvar
        .wait_timeout_while(guard, duration, |state| state.epoch == *seen_epoch)
        .unwrap_or_else(PoisonError::into_inner);
    if guard.epoch != *seen_epoch {
        *seen_epoch = guard.epoch;
        return true;
    }
    false
}

fn apply_runtime(mode: PowerMode, active: bool) {
    let (mutex, condvar) = state_gate();
    let changed = {
        let mut guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
        let next = PowerRuntimeState { mode, active };
        if guard.runtime == next {
            false
        } else {
            guard.runtime = next;
            guard.epoch = guard.epoch.wrapping_add(1);
            true
        }
    };
    if changed {
        condvar.notify_all();
    }
}

#[tauri::command]
pub fn get_system_low_power_mode() -> bool {
    let current = crate::platform::power::is_low_power_mode();
    SYSTEM_LOW_POWER.store(current, Ordering::SeqCst);
    current
}

#[tauri::command]
pub fn set_power_runtime_state(mode: PowerMode, active: bool) {
    apply_runtime(mode, active);
}

#[cfg(test)]
mod tests {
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
    fn runtime_state_updates_epoch_and_wakes_waiters() {
        let mut epoch = current_epoch();
        apply_runtime(PowerMode::Normal, false);
        assert!(wait_for_change(Duration::from_millis(5), &mut epoch));
        assert!(!wait_for_change(Duration::from_millis(5), &mut epoch));
        apply_runtime(PowerMode::Smart, true);
        assert!(wait_for_change(Duration::from_millis(5), &mut epoch));
        assert_eq!(runtime_state().active, true);
    }
}
