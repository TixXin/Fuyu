use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, OnceLock, PoisonError,
    },
};

use plugin_base::ServeError;
use serde_json::json;

use super::system_control_grants::{
    self as grants, GrantStore, PluginSystemGrant, RateBucket, SystemControlAuditEntry,
    SystemControlAuditOutcome, SystemControlScope, WriteCheckError,
};
use crate::events::Target;

pub const HOST_CHANGED_EVENT: &str = "systemControl.changed";
const MAX_WATCH_CONNECTIONS: usize = 8;

#[derive(Default)]
struct WatchSlot {
    owner_connection: Option<u64>,
    last_seq: Vec<(u64, u64)>,
}

static GRANTS: OnceLock<Mutex<GrantStore>> = OnceLock::new();
static WATCHING: AtomicBool = AtomicBool::new(false);
static WATCH_SLOT: Mutex<WatchSlot> = Mutex::new(WatchSlot {
    owner_connection: None,
    last_seq: Vec::new(),
});

pub fn init(grants_path: PathBuf) {
    let _ = GRANTS.set(Mutex::new(GrantStore::load(grants_path)));
}

fn store() -> MutexGuard<'static, GrantStore> {
    GRANTS
        .get_or_init(|| Mutex::new(GrantStore::load(std::env::temp_dir().join(grants::GRANTS_FILE_NAME))))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub fn with_grants<T>(read: impl FnOnce(&mut GrantStore) -> T) -> T {
    read(&mut store())
}

pub fn notify_change(kind: &'static str) {
    if !WATCHING.load(Ordering::Relaxed) {
        return;
    }
    let payload = json!({
        "kind": kind,
        "at": grants::unix_millis(),
    });
    if let Some(hub) = crate::settings::try_global() {
        hub.send(Target::PluginHost, HOST_CHANGED_EVENT, payload);
    }
}

pub fn stop_watching() {
    WATCHING.store(false, Ordering::SeqCst);
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    slot.owner_connection = None;
}

pub fn watch(watching: bool, seq: Option<u64>) -> bool {
    let mut slot = WATCH_SLOT.lock().unwrap_or_else(PoisonError::into_inner);
    if is_stale(&mut slot, Some(1), seq) {
        return WATCHING.load(Ordering::Relaxed);
    }
    WATCHING.store(watching, Ordering::SeqCst);
    slot.owner_connection = if watching { Some(1) } else { None };
    watching
}

fn is_stale(slot: &mut WatchSlot, connection_id: Option<u64>, seq: Option<u64>) -> bool {
    let (Some(connection), Some(seq)) = (connection_id, seq) else {
        return false;
    };
    match slot.last_seq.iter_mut().find(|(known, _)| *known == connection) {
        Some((_, last)) if seq <= *last => return true,
        Some((_, last)) => *last = seq,
        None => {
            if slot.last_seq.len() >= MAX_WATCH_CONNECTIONS {
                slot.last_seq.remove(0);
            }
            slot.last_seq.push((connection, seq));
        }
    }
    false
}

pub fn require_plugin_id(plugin_id: &str) -> Result<&str, ServeError> {
    let trimmed = plugin_id.trim();
    if grants::valid_plugin_id(trimmed) {
        Ok(trimmed)
    } else {
        Err(ServeError::new("forbidden", "A valid plugin id is required."))
    }
}

pub fn check_write_permission(
    plugin_id: &str,
    scope: SystemControlScope,
    action: &str,
    bucket: RateBucket,
) -> Result<(), ServeError> {
    let mut store = store();
    let now_ms = grants::unix_millis();
    store
        .check_write(plugin_id, scope, action, bucket, now_ms)
        .map_err(|error| match error {
            WriteCheckError::PermissionDenied => ServeError::new(
                "permission-denied",
                "User has not granted this system control permission in plugin details.",
            ),
            WriteCheckError::RateLimited => ServeError::new(
                "rate-limited",
                "Too many system control requests from this plugin in a short period.",
            ),
        })
}

pub fn record_outcome(
    plugin_id: &str,
    scope: SystemControlScope,
    action: &str,
    outcome: SystemControlAuditOutcome,
) {
    store().record_audit(SystemControlAuditEntry {
        at: grants::unix_millis(),
        plugin_id: plugin_id.to_owned(),
        scope,
        action: action.to_owned(),
        outcome,
        target: None,
    });
}

pub fn set_grant(plugin_id: &str, scope: SystemControlScope, granted: bool) -> Result<(Option<PluginSystemGrant>, Vec<PluginSystemGrant>), String> {
    let mut store = store();
    let updated = store.set_scope(plugin_id, scope, granted, grants::unix_millis())?;
    Ok((updated, store.list()))
}

pub fn clear_grants(plugin_id: &str) -> Result<(bool, Vec<PluginSystemGrant>), String> {
    let mut store = store();
    let cleared = store.clear(plugin_id)?;
    Ok((cleared, store.list()))
}
