use std::collections::{BTreeMap, VecDeque};

use plugin_base::ServeError;
use serde::{Deserialize, Serialize};

use super::system_control_grants::{
    GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
    RATE_LIMIT_WINDOW_MS,
};

pub const CAPTURE_RATE_LIMIT_MAX: usize = 10;
pub const READ_RATE_LIMIT_MAX: usize = 30;
pub const DEFAULT_MAX_WIDTH: u32 = 1920;
pub const MIN_MAX_WIDTH: u32 = 64;
pub const MAX_MAX_WIDTH: u32 = 4096;
pub const MAX_RECT_SIDE: u32 = 16_384;
pub const MAX_CAPTURE_BYTES: usize = 10 * 1024 * 1024;
pub const DEFAULT_JPEG_QUALITY: u8 = 85;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CapturePermissions {
    pub granted: bool,
    pub os_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureDisplay {
    pub id: String,
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureDisplays {
    pub displays: Vec<CaptureDisplay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureTarget {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureTargets {
    pub targets: Vec<CaptureTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CaptureImage {
    pub data_url: String,
    #[cfg_attr(feature = "ts-rs", ts(type = "\"image/png\" | \"image/jpeg\""))]
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Default)]
pub struct CaptureRates {
    calls: BTreeMap<(String, bool), VecDeque<i64>>,
}

impl CaptureRates {
    pub const fn new() -> Self {
        Self { calls: BTreeMap::new() }
    }

    pub fn allow(&mut self, plugin_id: &str, capture: bool, now_ms: i64) -> bool {
        let limit = if capture { CAPTURE_RATE_LIMIT_MAX } else { READ_RATE_LIMIT_MAX };
        let cutoff = now_ms.saturating_sub(RATE_LIMIT_WINDOW_MS);
        let window = self.calls.entry((plugin_id.to_owned(), capture)).or_default();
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

pub fn audit(store: &mut GrantStore, plugin_id: &str, action: &str, target: Option<&str>, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: plugin_id.to_owned(),
        scope: SystemControlScope::CaptureScreen,
        action: action.to_owned(),
        outcome,
        target: target.map(str::to_owned),
    });
}

pub struct CaptureGate<'a> {
    pub plugin_id: &'a str,
    pub restricted: bool,
    pub locked: bool,
    pub is_capture: bool,
    pub action: &'a str,
}

pub fn check_gate(store: &mut GrantStore, rates: &mut CaptureRates, gate: &CaptureGate<'_>, now_ms: i64) -> Result<(), ServeError> {
    if gate.restricted {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("forbidden", "A plugin installed by hand cannot capture the screen; install it from the market or trust it on the plugins page."));
    }
    if !store.has_scope(gate.plugin_id, SystemControlScope::CaptureScreen) {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("permission-denied", "User has not granted screen capture (capture:screen) to this plugin in plugin details."));
    }
    if gate.is_capture && gate.locked {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::ScreenLocked);
        return Err(ServeError::new("screen-locked", "Screen capture is unavailable while the screen is locked."));
    }
    if !rates.allow(gate.plugin_id, gate.is_capture, now_ms) {
        audit(store, gate.plugin_id, gate.action, None, now_ms, SystemControlAuditOutcome::RateLimited);
        return Err(ServeError::new("rate-limited", "Too many screen capture requests from this plugin in a short period."));
    }
    Ok(())
}

pub fn parse_format(format: Option<&str>) -> Result<CaptureFormat, ServeError> {
    match format {
        None | Some("png") => Ok(CaptureFormat::Png),
        Some("jpeg") => Ok(CaptureFormat::Jpeg),
        Some(_) => Err(ServeError::bad_params("capture.capture", "format must be \"png\" or \"jpeg\"")),
    }
}

pub fn parse_max_width(max_width: Option<u32>) -> Result<u32, ServeError> {
    match max_width {
        None => Ok(DEFAULT_MAX_WIDTH),
        Some(width) if (MIN_MAX_WIDTH..=MAX_MAX_WIDTH).contains(&width) => Ok(width),
        Some(_) => Err(ServeError::bad_params("capture.capture", format!("maxWidth must be between {MIN_MAX_WIDTH} and {MAX_MAX_WIDTH}"))),
    }
}

pub fn parse_quality(quality: Option<u8>) -> Result<u8, ServeError> {
    match quality {
        None => Ok(DEFAULT_JPEG_QUALITY),
        Some(value) if (1..=100).contains(&value) => Ok(value),
        Some(_) => Err(ServeError::bad_params("capture.capture", "quality must be between 1 and 100")),
    }
}

pub fn validate_rect(rect: CaptureRect) -> Result<CaptureRect, ServeError> {
    if rect.width == 0 || rect.height == 0 || rect.width > MAX_RECT_SIDE || rect.height > MAX_RECT_SIDE {
        return Err(ServeError::bad_params("capture.capture", format!("rect width and height must be 1..={MAX_RECT_SIDE}")));
    }
    Ok(rect)
}

#[cfg(test)]
mod tests {
    use super::{check_gate, CaptureGate, CaptureRates, CAPTURE_RATE_LIMIT_MAX};
    use crate::plugin_kernel::system_control_grants::{GrantStore, SystemControlScope};

    fn store() -> GrantStore {
        GrantStore::load(std::env::temp_dir().join(format!("fuyu-capture-test-{}.json", std::process::id())))
    }

    #[test]
    fn gate_enforces_restricted_grant_lock_and_rate_limit() {
        let mut grants = store();
        let mut rates = CaptureRates::new();
        let gate = |restricted, locked| CaptureGate { plugin_id: "@a/cap", restricted, locked, is_capture: true, action: "capture" };
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(true, false), 1000).err().map(|e| e.code).as_deref(), Some("forbidden"));
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, false), 1000).err().map(|e| e.code).as_deref(), Some("permission-denied"));
        let _ = grants.set_scope("@a/cap", SystemControlScope::CaptureScreen, true, 1000);
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, true), 1000).err().map(|e| e.code).as_deref(), Some("screen-locked"));
        for step in 0..CAPTURE_RATE_LIMIT_MAX {
            assert!(check_gate(&mut grants, &mut rates, &gate(false, false), 1000 + step as i64).is_ok());
        }
        assert_eq!(check_gate(&mut grants, &mut rates, &gate(false, false), 2000).err().map(|e| e.code).as_deref(), Some("rate-limited"));
        assert!(grants.audit().iter().any(|entry| entry.scope == SystemControlScope::CaptureScreen));
        let _ = grants.clear("@a/cap");
    }
}
