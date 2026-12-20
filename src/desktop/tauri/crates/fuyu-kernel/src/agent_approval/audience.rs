use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::{
    decision::{Decision, Kind},
    grants::GrantStore,
};

pub trait Audience: Send + Sync {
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
        let required = match kind {
            Kind::Permission => Decision::Allow,
            Kind::Question => Decision::Answer,
        };
        self.plugins
            .iter()
            .any(|plugin| grants.level_of(plugin).is_some_and(|level| level.allows(required)))
    }
}

static ATTENDANTS: Mutex<Attendants> = Mutex::new(Attendants::new());

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ApprovalSettings {
    on_island: bool,
}

pub fn asked_for(saved: Option<&str>) -> bool {
    saved.and_then(|text| serde_json::from_str::<ApprovalSettings>(text).ok()).unwrap_or_default().on_island
}

pub fn attendants_can_answer(kind: Kind) -> bool {
    let Some(service) = super::SERVICE.get() else { return false };
    let grants = service.grants.lock().unwrap_or_else(PoisonError::into_inner);
    ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).can_answer(kind, &grants)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostApprovalAttendance {
    pub plugins: Vec<String>,
}

pub fn has_mobile_attendant(plugins: &[String]) -> bool {
    plugins.iter().any(|plugin| plugin == "@fuyu/mobile-bridge")
}

pub fn attend_report(connection: u64, seq: u64, plugins: Vec<String>) -> (bool, HostApprovalAttendance) {
    let first = ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).report(connection, seq, plugins);
    let plugins = ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner).plugins.clone();
    if let Some(service) = crate::system::keep_awake_service::try_global() {
        let _ = service.set_phone_connected(has_mobile_attendant(&plugins));
    }
    (first, HostApprovalAttendance { plugins })
}

pub fn attend_gone(connection: u64) {
    let connected = {
        let mut guard = ATTENDANTS.lock().unwrap_or_else(PoisonError::into_inner);
        guard.gone(connection);
        has_mobile_attendant(&guard.plugins)
    };
    if let Some(service) = crate::system::keep_awake_service::try_global() {
        let _ = service.set_phone_connected(connected);
    }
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
