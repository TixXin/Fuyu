use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, PoisonError,
    },
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::system_control::with_grants;
use super::system_control_grants::{
    unix_millis, GrantStore, SystemControlAuditEntry, SystemControlAuditOutcome, SystemControlScope,
};

const MAX_PLUGIN_LENGTH: usize = 214;
const MAX_REASON_LENGTH: usize = 120;
const MAX_DISPLAY_NAME_LENGTH: usize = 64;
const MAX_AUDIT_TARGET_LENGTH: usize = 80;
pub(super) const RATE_WINDOW_MS: i64 = 10_000;
pub(super) const RATE_MAX_CALLS: usize = 5;
pub(super) const REJECTION_WINDOW_MS: i64 = 60_000;
pub(super) const REJECTION_MAX_COUNT: usize = 3;
pub(super) const COOLDOWN_MS: i64 = 60_000;

static BUSY: AtomicBool = AtomicBool::new(false);
static GATE: Mutex<BiometricsGate> = Mutex::new(BiometricsGate::new());

struct Waiting;

impl Waiting {
    fn take() -> Option<Self> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Default)]
struct PluginGateEntry {
    calls: VecDeque<i64>,
    rejections: VecDeque<i64>,
    cooldown_until: Option<i64>,
}

pub(super) struct BiometricsGate {
    entries: BTreeMap<String, PluginGateEntry>,
}

impl BiometricsGate {
    pub(super) const fn new() -> Self {
        Self { entries: BTreeMap::new() }
    }

    pub(super) fn check_before_prompt(&mut self, plugin: &str, now_ms: i64) -> Result<(), i64> {
        let entry = self.entries.entry(plugin.to_owned()).or_default();
        if let Some(until) = entry.cooldown_until {
            if now_ms < until {
                return Err(until.saturating_sub(now_ms).max(1));
            }
            entry.cooldown_until = None;
        }
        let call_cutoff = now_ms.saturating_sub(RATE_WINDOW_MS);
        while entry.calls.front().is_some_and(|at| *at <= call_cutoff) {
            entry.calls.pop_front();
        }
        if let Some(&oldest) = entry.calls.front() {
            if entry.calls.len() >= RATE_MAX_CALLS {
                return Err(oldest.saturating_add(RATE_WINDOW_MS).saturating_sub(now_ms).max(1));
            }
        }
        entry.calls.push_back(now_ms);
        Ok(())
    }

    pub(super) fn record_result(&mut self, plugin: &str, result: &PluginBiometricsResult, now_ms: i64) {
        let entry = self.entries.entry(plugin.to_owned()).or_default();
        if result.verified {
            entry.rejections.clear();
            entry.cooldown_until = None;
            return;
        }
        if !matches!(result.error.as_deref(), Some("cancelled" | "failed" | "lockout")) {
            return;
        }
        let cutoff = now_ms.saturating_sub(REJECTION_WINDOW_MS);
        while entry.rejections.front().is_some_and(|at| *at <= cutoff) {
            entry.rejections.pop_front();
        }
        entry.rejections.push_back(now_ms);
        if entry.rejections.len() >= REJECTION_MAX_COUNT {
            entry.cooldown_until = Some(now_ms.saturating_add(COOLDOWN_MS));
            entry.rejections.clear();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginBiometricsPermissions {
    pub(crate) granted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginBiometricsAvailability {
    pub(crate) available: bool,
    pub(crate) kind: Option<String>,
    pub(crate) label: Option<String>,
    pub(crate) device_passcode_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginBiometricsResult {
    pub(crate) verified: bool,
    pub(crate) error: Option<String>,
}

fn check_plugin(method: &str, plugin: &str) -> Result<(), ServeError> {
    let fits = (1..=MAX_PLUGIN_LENGTH).contains(&plugin.len())
        && plugin.chars().all(|c| c.is_ascii_alphanumeric() || "@/._~-".contains(c))
        && !plugin.starts_with(['.', '/'])
        && !plugin.contains("..");
    if fits {
        Ok(())
    } else {
        Err(ServeError::bad_params(method, "plugin is not a plugin id"))
    }
}

fn is_format_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

fn sanitize_single_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !ch.is_control() && !is_format_control(ch) {
            out.push(ch);
        }
    }
    out.trim().to_owned()
}

fn check_reason(method: &str, reason: &str) -> Result<String, ServeError> {
    let clean = sanitize_single_line(reason);
    if clean.is_empty() || clean.chars().count() > MAX_REASON_LENGTH {
        return Err(ServeError::bad_params(method, format!("reason must be 1-{MAX_REASON_LENGTH} characters")));
    }
    Ok(clean)
}

fn strip_name_prefix<'a>(reason: &'a str, name: &str) -> &'a str {
    let Some(rest) = reason.strip_prefix(name) else {
        return reason;
    };
    let trimmed = rest
        .strip_prefix('：')
        .or_else(|| rest.strip_prefix(':'))
        .map(str::trim)
        .unwrap_or("");
    if trimmed.is_empty() {
        reason
    } else {
        trimmed
    }
}

fn format_prompt_reason(
    method: &str,
    plugin: &str,
    display_name: Option<&str>,
    locale: Option<&str>,
    reason: &str,
) -> Result<(String, String), ServeError> {
    let clean_reason = check_reason(method, reason)?;
    let raw_name = sanitize_single_line(display_name.unwrap_or_default());
    let clean_name: String = raw_name.chars().take(MAX_DISPLAY_NAME_LENGTH).collect();
    let body = if clean_name.is_empty() { &clean_reason } else { strip_name_prefix(&clean_reason, &clean_name) };
    let en = locale == Some("en");
    let (prefix, sep) = if en { ("Plugin", ": ") } else { ("插件", "：") };
    let label = if clean_name.is_empty() || raw_name == plugin {
        String::new()
    } else {
        format!(" ({clean_name})")
    };
    let prompt = format!("{prefix} {plugin}{label}{sep}{body}");
    let audit_target: String = body.chars().take(MAX_AUDIT_TARGET_LENGTH).collect();
    Ok((prompt, audit_target))
}

fn record_audit(store: &mut GrantStore, plugin: &str, target: &str, now_ms: i64, outcome: SystemControlAuditOutcome) {
    store.record_audit(SystemControlAuditEntry {
        at: now_ms,
        plugin_id: plugin.to_owned(),
        scope: SystemControlScope::Biometrics,
        action: "authenticate".to_owned(),
        outcome,
        target: Some(target.to_owned()),
    });
}

pub(super) fn check_gate(
    store: &mut GrantStore,
    gate: &mut BiometricsGate,
    plugin: &str,
    target: &str,
    now_ms: i64,
) -> Result<u64, ServeError> {
    let Some(revision) = store.biometric_revision(plugin) else {
        record_audit(store, plugin, target, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new(
            "permission-denied",
            "biometrics/v1: user has not granted biometric verification (biometrics:authenticate) to this plugin in plugin details",
        ));
    };
    if let Err(retry_ms) = gate.check_before_prompt(plugin, now_ms) {
        record_audit(store, plugin, target, now_ms, SystemControlAuditOutcome::RateLimited);
        let seconds = retry_ms.saturating_add(999).div_euclid(1000).max(1);
        return Err(ServeError::new(
            "rate-limited",
            format!("biometrics/v1: too many recent biometric prompts or cancellations; retry in {seconds}s"),
        ).with_data(serde_json::json!({ "retryAfterMs": retry_ms })));
    }
    Ok(revision)
}

fn finish_prompt(
    store: &mut GrantStore,
    plugin: &str,
    revision: u64,
    target: &str,
    result: PluginBiometricsResult,
    now_ms: i64,
) -> Result<PluginBiometricsResult, ServeError> {
    if store.biometric_revision(plugin) != Some(revision) {
        record_audit(store, plugin, target, now_ms, SystemControlAuditOutcome::Denied);
        return Err(ServeError::new("permission-denied", "biometrics/v1: grant changed during authentication"));
    }
    let outcome = if result.verified { SystemControlAuditOutcome::Succeeded } else { SystemControlAuditOutcome::Failed };
    record_audit(store, plugin, target, now_ms, outcome);
    Ok(result)
}

#[allow(dead_code)]
fn biometry_info(raw_type: isize) -> Option<(&'static str, &'static str)> {
    match raw_type {
        1 => Some(("touch-id", "Touch ID")),
        2 => Some(("face-id", "Face ID")),
        4 => Some(("optic-id", "Optic ID")),
        _ => None,
    }
}

#[allow(dead_code)]
fn map_la_error(code: Option<isize>) -> &'static str {
    match code {
        Some(-2 | -4 | -9) => "cancelled",
        Some(-5 | -6) => "unavailable",
        Some(-7) => "not-enrolled",
        Some(-8) => "lockout",
        _ => "failed",
    }
}

#[cfg(target_os = "macos")]
#[path = "../macos/biometrics.rs"]
mod platform;

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::{PluginBiometricsAvailability, PluginBiometricsResult};

    pub(super) fn available() -> PluginBiometricsAvailability {
        PluginBiometricsAvailability {
            available: false,
            kind: None,
            label: None,
            device_passcode_fallback: false,
        }
    }

    pub(super) fn authenticate(_reason: &str, _allow_device_passcode: bool) -> PluginBiometricsResult {
        PluginBiometricsResult { verified: false, error: Some("unavailable".to_owned()) }
    }
}

#[host_service("pluginKernel.biometricsPermissions")]
pub(crate) fn biometrics_permissions(plugin: String) -> Result<PluginBiometricsPermissions, ServeError> {
    check_plugin("pluginKernel.biometricsPermissions", &plugin)?;
    let granted = with_grants(|store| store.has_scope(&plugin, SystemControlScope::Biometrics));
    Ok(PluginBiometricsPermissions { granted })
}

#[host_service("pluginKernel.biometricsAvailable")]
pub(crate) fn biometrics_available(plugin: String) -> Result<PluginBiometricsAvailability, ServeError> {
    check_plugin("pluginKernel.biometricsAvailable", &plugin)?;
    Ok(platform::available())
}

#[host_service("pluginKernel.biometricsAuthenticate", timeout_ms = 65000)]
pub(crate) async fn biometrics_authenticate(
    plugin: String,
    reason: String,
    allow_device_passcode: Option<bool>,
    display_name: Option<String>,
    locale: Option<String>,
) -> Result<PluginBiometricsResult, ServeError> {
    const METHOD: &str = "pluginKernel.biometricsAuthenticate";
    check_plugin(METHOD, &plugin)?;
    let (prompt_reason, audit_target) =
        format_prompt_reason(METHOD, &plugin, display_name.as_deref(), locale.as_deref(), &reason)?;
    let allow_fallback = allow_device_passcode.unwrap_or(true);
    let _waiting = Waiting::take().ok_or_else(|| ServeError::new("busy", "biometrics/v1: another authentication prompt is already open"))?;
    let revision = {
        let mut gate = GATE.lock().unwrap_or_else(PoisonError::into_inner);
        with_grants(|store| check_gate(store, &mut gate, &plugin, &audit_target, unix_millis()))?
    };
    let result = tauri::async_runtime::spawn_blocking(move || platform::authenticate(&prompt_reason, allow_fallback))
        .await
        .map_err(|error| ServeError::new("failed", format!("biometrics/v1: authentication task failed: {error}")))?;
    let done_ms = unix_millis();
    let result = with_grants(|store| finish_prompt(store, &plugin, revision, &audit_target, result, done_ms))?;
    GATE.lock().unwrap_or_else(PoisonError::into_inner).record_result(&plugin, &result, done_ms);
    Ok(result)
}

#[cfg(test)]
#[path = "biometrics_tests.rs"]
mod tests;
