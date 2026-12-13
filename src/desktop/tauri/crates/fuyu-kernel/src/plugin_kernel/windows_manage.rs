use std::collections::{BTreeMap, VecDeque};

use plugin_base::ServeError;
use serde::Serialize;

use super::system_control_grants::{
    GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};

pub const READ_RATE_LIMIT_MAX: usize = 30;
pub const WRITE_RATE_LIMIT_MAX: usize = 20;
const MAX_EXTENT: f64 = 100_000.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostWindowsPermissions {
    pub read: bool,
    pub write: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateError {
    Forbidden,
    PermissionDenied,
    RateLimited,
}

#[derive(Debug, Default)]
pub struct WindowsRates {
    calls: BTreeMap<(String, bool), VecDeque<i64>>,
}

impl WindowsRates {
    pub const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    fn allow(&mut self, plugin_id: &str, write: bool, now_ms: i64) -> bool {
        let limit = if write { WRITE_RATE_LIMIT_MAX } else { READ_RATE_LIMIT_MAX };
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry((plugin_id.to_owned(), write)).or_default();
        while window.front().is_some_and(|at| *at < cutoff) {
            window.pop_front();
        }
        if window.len() >= limit {
            return false;
        }
        window.push_back(now_ms);
        true
    }
}

pub struct Gate<'a> {
    pub plugin_id: &'a str,
    pub restricted: bool,
    pub write: bool,
    pub action: &'a str,
    pub target: Option<&'a str>,
}

fn scope_of(write: bool) -> SystemControlScope {
    if write {
        SystemControlScope::WindowsWrite
    } else {
        SystemControlScope::WindowsRead
    }
}

pub fn audit(store: &mut GrantStore, gate: &Gate, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: gate.plugin_id.to_owned(),
        scope: scope_of(gate.write),
        action: gate.action.to_owned(),
        outcome,
        target: gate.target.map(str::to_owned),
    });
}

pub fn check_gate(store: &mut GrantStore, rates: &mut WindowsRates, gate: &Gate, now_ms: i64) -> Result<(), GateError> {
    if gate.restricted {
        audit(store, gate, now_ms, SystemControlAuditOutcome::Denied);
        return Err(GateError::Forbidden);
    }
    let read = store.has_scope(gate.plugin_id, SystemControlScope::WindowsRead);
    let write = store.has_scope(gate.plugin_id, SystemControlScope::WindowsWrite);
    if !read || (gate.write && !write) {
        audit(store, gate, now_ms, SystemControlAuditOutcome::Denied);
        return Err(GateError::PermissionDenied);
    }
    if !rates.allow(gate.plugin_id, gate.write, now_ms) {
        audit(store, gate, now_ms, SystemControlAuditOutcome::RateLimited);
        return Err(GateError::RateLimited);
    }
    Ok(())
}

pub fn gate_error(error: GateError) -> ServeError {
    match error {
        GateError::Forbidden => ServeError::new(
            "forbidden",
            "A plugin installed by hand cannot manage windows; install it from the market or trust it on the plugins page.",
        ),
        GateError::PermissionDenied => ServeError::new(
            "permission-denied",
            "User has not granted window management to this plugin in plugin details.",
        ),
        GateError::RateLimited => ServeError::new("rate-limited", "Too many window management requests from this plugin in a short period."),
    }
}

pub fn parse_id(id: &str) -> Result<u64, ServeError> {
    id.trim()
        .parse::<u64>()
        .ok()
        .filter(|value| *value != 0)
        .ok_or_else(|| ServeError::new("bad-params", "Window id must be an id from list()."))
}

pub fn require_finite(value: f64, name: &str) -> Result<f64, ServeError> {
    if value.is_finite() && value.abs() <= MAX_EXTENT {
        Ok(value)
    } else {
        Err(ServeError::new("bad-params", format!("{name} must be a finite number of logical pixels.")))
    }
}

pub fn require_extent(value: f64, name: &str) -> Result<f64, ServeError> {
    let value = require_finite(value, name)?;
    if value >= 1.0 {
        Ok(value)
    } else {
        Err(ServeError::new("bad-params", format!("{name} must be at least 1 logical pixel.")))
    }
}

#[cfg(test)]
#[path = "windows_manage_tests.rs"]
mod tests;
