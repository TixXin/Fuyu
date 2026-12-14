use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread;
use std::time::Duration;

use crate::system::power_mode::{self, PowerMode, PowerRuntimeState};

use super::{env, snapshot::AgentStatusSnapshot, PLUGIN_ID};

const STATUS_CHANGED_EVENT: &str = "agent-status-changed";
const ACTIVE_CHECK: Duration = Duration::from_millis(200);
const SMART_IDLE_CHECK: Duration = Duration::from_millis(500);
const SAVER_IDLE_CHECK: Duration = Duration::from_millis(1000);
const SWITCHED_OFF_CHECK: Duration = Duration::from_secs(1);

static STARTED: AtomicBool = AtomicBool::new(false);

pub fn is_running() -> bool {
    STARTED.load(Ordering::Relaxed)
}

pub fn ensure_started(read: impl Fn() -> Result<AgentStatusSnapshot, String> + Send + 'static) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = thread::Builder::new().name("agent-status-watch".into()).spawn(move || watch(&read));
    if spawned.is_err() {
        STARTED.store(false, Ordering::SeqCst);
    }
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

fn watch(read: &dyn Fn() -> Result<AgentStatusSnapshot, String>) {
    let (wake_tx, wake_rx) = mpsc::channel::<()>();
    let _power_wake = power_mode::on_change(move || {
        let _ = wake_tx.send(());
    });
    let mut last: Option<AgentStatusSnapshot> = None;
    loop {
        if !crate::builtins::is_enabled(PLUGIN_ID) {
            last = None;
            let _ = wake_rx.recv_timeout(SWITCHED_OFF_CHECK);
            while wake_rx.try_recv().is_ok() {}
            continue;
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
        let _ = wake_rx.recv_timeout(wait);
        while wake_rx.try_recv().is_ok() {}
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
}
