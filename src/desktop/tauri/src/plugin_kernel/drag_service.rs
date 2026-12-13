use std::sync::{Mutex, PoisonError};

use fuyu_kernel::plugin_kernel::drag_service::{
    audit, check_gate, DragPermissions, DragRates, DragStartResult,
};
#[cfg(test)]
use fuyu_kernel::plugin_kernel::drag_service::DRAG_RATE_LIMIT_MAX;
use plugin_base::{host_service, ServeError};

use super::system_control::{require_plugin_id, with_grants};
use super::system_control_grants::{unix_millis, SystemControlAuditOutcome, SystemControlScope};

static RATES: Mutex<DragRates> = Mutex::new(DragRates::new());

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
