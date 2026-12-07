use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter};

use super::snapshot::AgentStatusSnapshot;

const STATUS_CHANGED_EVENT: &str = "agent-status-changed";
const CHECK_EVERY: Duration = Duration::from_millis(200);
const SWITCHED_OFF_CHECK: Duration = Duration::from_secs(1);

static STARTED: AtomicBool = AtomicBool::new(false);

pub(super) fn is_running() -> bool {
    STARTED.load(Ordering::Relaxed)
}

pub(super) fn ensure_started(app: &AppHandle) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = thread::Builder::new().name("agent-status-watch".into()).spawn(move || watch(app));
    if spawned.is_err() {
        STARTED.store(false, Ordering::SeqCst);
    }
}

fn watch(app: AppHandle) {
    let mut last = None;
    loop {
        if !super::background::switched_on() {
            last = None;
            thread::sleep(SWITCHED_OFF_CHECK);
            continue;
        }
        if let Ok(snapshot) = super::read_agent_status(app.clone()) {
            let had_baseline = last.is_some();
            if let Some(next) = changed(last.as_ref(), &snapshot) {
                let _ = app.emit(STATUS_CHANGED_EVENT, &snapshot);
                if had_baseline {
                    super::host::notify_changed();
                }
                last = Some(next);
            }
        }
        thread::sleep(CHECK_EVERY);
    }
}

pub(super) fn changed(last: Option<&Value>, snapshot: &AgentStatusSnapshot) -> Option<Value> {
    let mut value = serde_json::to_value(snapshot).ok()?;
    if let Some(object) = value.as_object_mut() {
        object.remove("updatedAt");
    }
    (last != Some(&value)).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_status::snapshot::default_agent_status_snapshot;

    #[test]
    fn only_a_real_change_is_reported() {
        let mut snapshot = default_agent_status_snapshot("status.json".into());
        let first = changed(None, &snapshot).expect("the first read is reported");
        snapshot.updated_at += 1_000;
        assert!(changed(Some(&first), &snapshot).is_none());
        snapshot.status_path = "other.json".into();
        assert!(changed(Some(&first), &snapshot).is_some());
    }
}
