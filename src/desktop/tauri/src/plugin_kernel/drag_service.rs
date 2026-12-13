use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, PoisonError},
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::system_control::{require_plugin_id, with_grants};
use super::system_control_grants::{
    unix_millis, GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};

pub(crate) const DRAG_RATE_LIMIT_MAX: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DragPermissions {
    pub granted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DragStartResult {
    pub dropped: bool,
}

#[derive(Debug, Default)]
pub(crate) struct DragRates {
    calls: BTreeMap<String, VecDeque<i64>>,
}

impl DragRates {
    pub(crate) const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub(crate) fn allow(&mut self, plugin_id: &str, now_ms: i64) -> bool {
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

static RATES: Mutex<DragRates> = Mutex::new(DragRates::new());

fn audit(store: &mut GrantStore, plugin_id: &str, target: Option<&str>, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: plugin_id.to_owned(),
        scope: SystemControlScope::DragFiles,
        action: "drag.start".to_owned(),
        outcome,
        target: target.map(str::to_owned),
    });
}

pub(crate) fn check_gate(store: &mut GrantStore, rates: &mut DragRates, plugin_id: &str, restricted: bool, now_ms: i64) -> Result<(), ServeError> {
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

#[host_service("drag.permissions")]
fn host_permissions(plugin_id: String, restricted: Option<bool>) -> Result<DragPermissions, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?;
    let granted = !restricted.unwrap_or(false) && with_grants(|store| store.has_scope(plugin_id, SystemControlScope::DragFiles));
    Ok(DragPermissions { granted })
}

#[host_service("drag.start", timeout_ms = 60_000)]
async fn host_start(plugin_id: String, restricted: Option<bool>, paths: Vec<String>) -> Result<DragStartResult, ServeError> {
    let plugin_id = require_plugin_id(&plugin_id)?.to_owned();
    let max_paths = crate::file_shelf::MAX_PATHS;
    if !(1..=max_paths).contains(&paths.len()) || paths.iter().any(|path| path.trim().is_empty()) {
        return Err(ServeError::bad_params("drag.start", format!("paths must hold 1-{max_paths} non-empty file paths")));
    }
    let now_ms = unix_millis();
    {
        let mut rates = RATES.lock().unwrap_or_else(PoisonError::into_inner);
        with_grants(|store| check_gate(store, &mut rates, &plugin_id, restricted.unwrap_or(false), now_ms))?;
    }
    let target = format!("{} files", paths.len());
    match crate::file_shelf::drag_paths_for_host(paths).await {
        Ok(dropped) => {
            with_grants(|store| audit(store, &plugin_id, Some(&target), unix_millis(), SystemControlAuditOutcome::Succeeded));
            Ok(DragStartResult { dropped })
        }
        Err(error) => {
            with_grants(|store| audit(store, &plugin_id, Some(&target), unix_millis(), SystemControlAuditOutcome::Failed));
            Err(ServeError::new("failed", error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{check_gate, DragRates, DRAG_RATE_LIMIT_MAX};
    use crate::plugin_kernel::system_control_grants::{GrantStore, SystemControlScope};

    #[test]
    fn drag_gate_enforces_restricted_grant_rate_and_registration() {
        let mut grants = GrantStore::load(std::env::temp_dir().join(format!("fuyu-drag-test-{}.json", std::process::id())));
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

        let serve = plugin_base::Serve::registered().unwrap_or_default();
        let names = serve.names();
        for method in ["drag.permissions", "drag.start"] {
            assert!(names.contains(&method), "{method} is not registered");
        }
    }
}
