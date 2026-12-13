use std::collections::{BTreeMap, VecDeque};

use plugin_base::ServeError;
use serde::Serialize;

use super::system_control_grants::{
    GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};

pub const DRAG_RATE_LIMIT_MAX: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DragPermissions {
    pub granted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DragStartResult {
    pub dropped: bool,
}

#[derive(Debug, Default)]
pub struct DragRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl DragRates {
    pub const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry(plugin_id.to_owned()).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= DRAG_RATE_LIMIT_MAX {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

pub fn audit(store: &mut GrantStore, plugin_id: &str, target: Option<&str>, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: plugin_id.to_owned(),
        scope: SystemControlScope::DragFiles,
        action: "drag.start".to_owned(),
        outcome,
        target: target.map(str::to_owned),
    });
}

pub fn check_gate(store: &mut GrantStore, rates: &mut DragRates, plugin_id: &str, restricted: bool, now_ms: i64) -> Result<(), ServeError> {
    if restricted {
        audit(store, plugin_id, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("forbidden", "A plugin installed by hand cannot start native file drags; install it from the market or trust it on the plugins page."));
    }
    if !store.has_scope(plugin_id, SystemControlScope::DragFiles) {
        audit(store, plugin_id, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("permission-denied", "User has not granted native file drag (drag:files) to this plugin in plugin details."));
    }
    if !rates.allow(plugin_id, now_ms) {
        audit(store, plugin_id, None, now_ms, SystemControlAuditOutcome::RateLimited);
        return Err(ServeError::new("rate-limited", "Too many native file drag requests from this plugin in a short period."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{check_gate, DragRates, DRAG_RATE_LIMIT_MAX};
    use crate::plugin_kernel::system_control_grants::{GrantStore, SystemControlScope};

    #[test]
    fn drag_gate_enforces_restricted_grant_and_rate_limit() {
        let mut grants = GrantStore::load(std::env::temp_dir().join(format!("fuyu-drag-kernel-test-{}.json", std::process::id())));
        let mut rates = DragRates::new();
        assert_eq!(check_gate(&mut grants, &mut rates, "@a/drag", true, 1000).err().map(|e| e.code).as_deref(), Some("forbidden"));
        assert_eq!(check_gate(&mut grants, &mut rates, "@a/drag", false, 1000).err().map(|e| e.code).as_deref(), Some("permission-denied"));
        let _ = grants.set_scope("@a/drag", SystemControlScope::DragFiles, true, 1000);
        for step in 0..DRAG_RATE_LIMIT_MAX {
            assert!(check_gate(&mut grants, &mut rates, "@a/drag", false, 1000 + step as i64).is_ok());
        }
        assert_eq!(check_gate(&mut grants, &mut rates, "@a/drag", false, 2000).err().map(|e| e.code).as_deref(), Some("rate-limited"));
        assert!(grants.audit().iter().any(|entry| entry.scope == SystemControlScope::DragFiles));
        let _ = grants.clear("@a/drag");
    }
}
