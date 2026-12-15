use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use crate::system::power_mode::{self, PowerMode, PowerRuntimeState};

use super::{env, snapshot::AgentStatusSnapshot};

const STATUS_CHANGED_EVENT: &str = "agent-status-changed";
const ACTIVE_CHECK: Duration = Duration::from_millis(200);
const SMART_IDLE_CHECK: Duration = Duration::from_millis(500);
const SAVER_IDLE_CHECK: Duration = Duration::from_millis(1000);

type Reader = Arc<dyn Fn() -> Result<AgentStatusSnapshot, String> + Send + Sync>;

#[derive(Default)]
struct WatchState {
    reader: Option<Reader>,
    desired: bool,
    running: bool,
    generation: u64,
    rung: bool,
}

static STATE: OnceLock<Mutex<WatchState>> = OnceLock::new();
static BELL: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, WatchState> {
    STATE.get_or_init(|| Mutex::new(WatchState::default())).lock().unwrap_or_else(PoisonError::into_inner)
}

struct WatchGuard {
    generation: u64,
    armed: bool,
}

impl WatchGuard {
    fn new(generation: u64) -> Self {
        Self { generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = lock();
        if state.generation == self.generation {
            state.running = false;
            BELL.notify_all();
        }
    }
}

pub fn is_running() -> bool {
    lock().running
}

fn spawn_locked(mut state: MutexGuard<'static, WatchState>) {
    if !state.desired || state.running {
        drop(state);
        BELL.notify_all();
        return;
    }
    let Some(reader) = state.reader.clone() else {
        drop(state);
        return;
    };
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    state.running = true;
    drop(state);
    let spawned = thread::Builder::new().name("agent-status-watch".into()).spawn(move || watch(reader, generation));
    if spawned.is_err() {
        let mut state = lock();
        if state.generation == generation {
            state.running = false;
        }
        drop(state);
        BELL.notify_all();
    }
}

pub fn ensure_started(read: impl Fn() -> Result<AgentStatusSnapshot, String> + Send + Sync + 'static) {
    let mut state = lock();
    if state.reader.is_none() {
        state.reader = Some(Arc::new(read));
    }
    spawn_locked(state);
}

pub fn start() {
    let mut state = lock();
    state.desired = true;
    state.rung = true;
    spawn_locked(state);
}

pub fn stop() {
    let mut state = lock();
    state.desired = false;
    state.rung = true;
    drop(state);
    BELL.notify_all();
}

pub fn has_active_agent(snapshot: &AgentStatusSnapshot) -> bool {
    snapshot.agents.values().any(|status| matches!(status.phase.as_str(), "running" | "waiting"))
        || snapshot.others.iter().any(|status| matches!(status.phase.as_str(), "running" | "waiting"))
}

pub fn watch_interval(active_agent: bool, state: PowerRuntimeState) -> Duration {
    if active_agent {
        return ACTIVE_CHECK;
    }
    match (state.mode, state.active) {
        (PowerMode::Normal, _) | (PowerMode::Smart, true) => ACTIVE_CHECK,
        (PowerMode::Smart, false) | (PowerMode::Saver, true) => SMART_IDLE_CHECK,
        (PowerMode::Saver, false) => SAVER_IDLE_CHECK,
    }
}

pub fn snapshot_changed(last: Option<&AgentStatusSnapshot>, next: &AgentStatusSnapshot) -> bool {
    super::snapshot::snapshot_changed(last, next)
}

fn watch(read: Reader, generation: u64) {
    let mut guard = WatchGuard::new(generation);
    let _power_wake = power_mode::on_change(|| {
        let mut state = lock();
        state.rung = true;
        drop(state);
        BELL.notify_all();
    });
    let mut last: Option<AgentStatusSnapshot> = None;
    loop {
        {
            let mut state = lock();
            state.rung = false;
            if !state.desired {
                if state.generation == generation {
                    state.running = false;
                }
                guard.disarm();
                drop(state);
                BELL.notify_all();
                return;
            }
        }
        let mut active_agent = false;
        if let Ok(snapshot) = read() {
            active_agent = has_active_agent(&snapshot);
            if snapshot_changed(last.as_ref(), &snapshot) {
                let had_baseline = last.is_some();
                crate::settings::send_everywhere(STATUS_CHANGED_EVENT, &snapshot);
                if had_baseline {
                    env::notify_host_changed();
                }
                env::wake_notices();
                last = Some(snapshot);
            }
        }
        let wait = watch_interval(active_agent, power_mode::runtime_state());
        let state = lock();
        drop(
            BELL.wait_timeout_while(state, wait, |state| !state.rung && state.desired)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_status::snapshot::default_agent_status_snapshot;

    #[test]
    fn only_a_real_change_is_reported() {
        let mut snapshot = default_agent_status_snapshot("status.json".into());
        assert!(snapshot_changed(None, &snapshot));
        let first = snapshot.clone();
        snapshot.updated_at += 1_000;
        assert!(!snapshot_changed(Some(&first), &snapshot));
        snapshot.status_path = "other.json".into();
        assert!(snapshot_changed(Some(&first), &snapshot));

        // Heartbeat updated_at ticks while an agent stays running on the same task must not re-fire scans.
        let mut running_a = default_agent_status_snapshot("status.json".into());
        running_a.agents.get_mut("claudeCode").unwrap().phase = "running".into();
        running_a.agents.get_mut("claudeCode").unwrap().updated_at = 1_000;
        let mut running_b = running_a.clone();
        running_b.agents.get_mut("claudeCode").unwrap().updated_at = 2_000;
        assert!(!snapshot_changed(Some(&running_a), &running_b));

        // Changing phase or task_id (or a new completion timestamp) still reports a change.
        let mut done_a = running_a.clone();
        done_a.agents.get_mut("claudeCode").unwrap().phase = "completed".into();
        assert!(snapshot_changed(Some(&running_a), &done_a));
        let mut done_b = done_a.clone();
        done_b.agents.get_mut("claudeCode").unwrap().updated_at = 3_000;
        assert!(snapshot_changed(Some(&done_a), &done_b));
        let mut running_new_task = running_a.clone();
        running_new_task.agents.get_mut("claudeCode").unwrap().task_id = Some("t2".into());
        assert!(snapshot_changed(Some(&running_a), &running_new_task));
    }

    #[test]
    fn idle_collapsed_poll_slows_with_power_mode_while_active_agents_stay_fast() {
        let collapsed_smart = PowerRuntimeState { mode: PowerMode::Smart, active: false };
        let expanded_smart = PowerRuntimeState { mode: PowerMode::Smart, active: true };
        let collapsed_saver = PowerRuntimeState { mode: PowerMode::Saver, active: false };
        let collapsed_normal = PowerRuntimeState { mode: PowerMode::Normal, active: false };
        assert_eq!(watch_interval(true, collapsed_saver), ACTIVE_CHECK);
        assert_eq!(watch_interval(false, collapsed_normal), ACTIVE_CHECK);
        assert_eq!(watch_interval(false, expanded_smart), ACTIVE_CHECK);
        assert_eq!(watch_interval(false, collapsed_smart), SMART_IDLE_CHECK);
        assert_eq!(watch_interval(false, collapsed_saver), SAVER_IDLE_CHECK);
    }

    #[test]
    fn status_watch_starts_only_when_enabled_exits_on_stop_and_restarts() {
        let wait_until = |predicate: &dyn Fn() -> bool| -> bool {
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                if predicate() {
                    return true;
                }
                thread::sleep(Duration::from_millis(10));
            }
            predicate()
        };

        stop();
        assert!(wait_until(&|| !is_running()));

        ensure_started(|| Ok(default_agent_status_snapshot("status.json".into())));
        assert!(!is_running());

        start();
        assert!(wait_until(&|| is_running()));

        stop();
        assert!(wait_until(&|| !is_running()));

        start();
        assert!(wait_until(&|| is_running()));

        stop();
        assert!(wait_until(&|| !is_running()));
    }
}
