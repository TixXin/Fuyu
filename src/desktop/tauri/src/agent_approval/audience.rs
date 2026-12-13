use std::sync::{Mutex, PoisonError};

use plugin_base::{host_service, ServeError};
use serde::{Deserialize, Serialize};

use super::{
    decision::Kind,
    grants::{ApprovalGrantLevel, GrantStore},
};
use crate::kernel::{self, outlet, settings::AGENT_APPROVAL_KEY};

pub(super) trait Audience: Send + Sync {
    fn island_open(&self) -> bool;
    fn wanted(&self) -> bool;
    fn others_can_answer(&self, kind: Kind) -> bool;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Attendants {
    connection: Option<u64>,
    seq: u64,
    plugins: Vec<String>,
}

impl Attendants {
    pub(super) const fn new() -> Self {
        Self { connection: None, seq: 0, plugins: Vec::new() }
    }

    pub(super) fn report(&mut self, connection: u64, seq: u64, plugins: Vec<String>) -> bool {
        let known = self.connection == Some(connection);
        if known && seq <= self.seq {
            return false;
        }
        *self = Self { connection: Some(connection), seq, plugins };
        !known
    }

    pub(super) fn gone(&mut self, connection: u64) {
        if self.connection == Some(connection) {
            *self = Self::new();
        }
    }

    pub(super) fn can_answer(&self, kind: Kind, grants: &GrantStore) -> bool {
        kind == Kind::Permission && self.plugins.iter().any(|plugin| grants.level_of(plugin) == Some(ApprovalGrantLevel::AllowAndDeny))
    }
}

static ATTENDANTS: Mutex<Attendants> = Mutex::new(Attendants::new());

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ApprovalSettings {
    on_island: bool,
}

pub(super) fn asked_for(saved: Option<&str>) -> bool {
    saved.and_then(|text| serde_json::from_str::<ApprovalSettings>(text).ok()).unwrap_or_default().on_island
}

pub(super) struct Desk;

impl Audience for Desk {
    fn island_open(&self) -> bool {
        kernel::shell::island_open()
    }

    fn wanted(&self) -> bool {
        super::switched_on() && asked_for(kernel::settings().text(AGENT_APPROVAL_KEY)) && !outlet::paused() && !kernel::shell::game_quiet()
    }

    fn others_can_answer(&self, kind: Kind) -> bool {
        let Some(service) = super::SERVICE.get() else { return false };
        let grants = service.grants.lock().unwrap_or_else(PoisonError::into_inner);
        ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).can_answer(kind, &grants)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostApprovalAttendance {
    pub(super) plugins: Vec<String>,
}

#[host_service("approvals.attend")]
fn attend_for_host(call: &plugin_base::Call, plugins: Vec<String>, seq: u64) -> Result<HostApprovalAttendance, ServeError> {
    let connection = call.connection_id();
    if call.peer_gone() {
        return Err(ServeError::new("peer-gone", "The plugin host is gone."));
    }
    let first = ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).report(connection, seq, plugins);
    if first {
        call.on_peer_gone(move || ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).gone(connection));
    }
    let plugins = ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).plugins.clone();
    Ok(HostApprovalAttendance { plugins })
}

#[cfg(test)]
pub(super) struct IslandAlwaysOpen;

#[cfg(test)]
impl Audience for IslandAlwaysOpen {
    fn island_open(&self) -> bool {
        true
    }

    fn wanted(&self) -> bool {
        true
    }

    fn others_can_answer(&self, _kind: Kind) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "audience_tests.rs"]
mod tests;
