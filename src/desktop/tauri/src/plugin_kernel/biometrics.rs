use std::sync::atomic::{AtomicBool, Ordering};

use plugin_base::{host_service, ServeError};
use serde::Serialize;

const MAX_PLUGIN_LENGTH: usize = 214;
const MAX_REASON_LENGTH: usize = 200;

static BUSY: AtomicBool = AtomicBool::new(false);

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

fn check_reason(method: &str, reason: &str) -> Result<String, ServeError> {
    let trimmed = reason.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_REASON_LENGTH {
        return Err(ServeError::bad_params(method, format!("reason must be 1-{MAX_REASON_LENGTH} characters")));
    }
    Ok(trimmed.to_owned())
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
mod platform {
    use std::{ptr::NonNull, sync::mpsc, time::Duration};

    use block2::RcBlock;
    use objc2::{
        msg_send,
        rc::{autoreleasepool, Retained},
        runtime::{AnyClass, AnyObject, Bool},
    };
    use objc2_foundation::{NSError, NSString};

    use super::{biometry_info, map_la_error, PluginBiometricsAvailability, PluginBiometricsResult};

    #[link(name = "LocalAuthentication", kind = "framework")]
    extern "C" {}

    const LA_POLICY_BIOMETRICS: isize = 1;
    const LA_POLICY_OWNER: isize = 2;
    const AUTH_WAIT: Duration = Duration::from_secs(60);

    fn new_context() -> Option<Retained<AnyObject>> {
        let cls = AnyClass::get(c"LAContext")?;
        let raw: *mut AnyObject = unsafe { msg_send![cls, alloc] };
        if raw.is_null() {
            return None;
        }
        let initialized: *mut AnyObject = unsafe { msg_send![raw, init] };
        unsafe { Retained::from_raw(initialized) }
    }

    fn can_evaluate(context: &AnyObject, policy: isize) -> Result<(), Option<isize>> {
        let mut error: *mut NSError = std::ptr::null_mut();
        let ok: Bool = unsafe { msg_send![context, canEvaluatePolicy: policy, error: &mut error] };
        if ok.as_bool() {
            Ok(())
        } else {
            let code = NonNull::new(error).map(|ptr| unsafe { ptr.as_ref().code() });
            Err(code)
        }
    }

    pub(super) fn available() -> PluginBiometricsAvailability {
        autoreleasepool(|_| {
            let Some(context) = new_context() else {
                return PluginBiometricsAvailability {
                    available: false,
                    kind: None,
                    label: None,
                    device_passcode_fallback: false,
                };
            };
            let bio_ok = can_evaluate(&context, LA_POLICY_BIOMETRICS).is_ok();
            let raw_type: isize = unsafe { msg_send![&*context, biometryType] };
            let owner_ok = can_evaluate(&context, LA_POLICY_OWNER).is_ok();
            let (kind, label) = if bio_ok {
                match biometry_info(raw_type) {
                    Some((k, l)) => (Some(k.to_owned()), Some(l.to_owned())),
                    None => (None, None),
                }
            } else {
                (None, None)
            };
            PluginBiometricsAvailability {
                available: bio_ok && kind.is_some(),
                kind,
                label,
                device_passcode_fallback: owner_ok,
            }
        })
    }

    pub(super) fn authenticate(reason: &str, allow_device_passcode: bool) -> PluginBiometricsResult {
        autoreleasepool(|_| {
            let Some(context) = new_context() else {
                return PluginBiometricsResult { verified: false, error: Some("unavailable".to_owned()) };
            };
            let policy = if allow_device_passcode { LA_POLICY_OWNER } else { LA_POLICY_BIOMETRICS };
            if let Err(code) = can_evaluate(&context, policy) {
                return PluginBiometricsResult { verified: false, error: Some(map_la_error(code).to_owned()) };
            }
            let (sender, receiver) = mpsc::channel();
            let handler = RcBlock::new(move |success: Bool, error: *mut NSError| {
                let result = if success.as_bool() {
                    PluginBiometricsResult { verified: true, error: None }
                } else {
                    let code = NonNull::new(error).map(|ptr| unsafe { ptr.as_ref().code() });
                    PluginBiometricsResult { verified: false, error: Some(map_la_error(code).to_owned()) }
                };
                let _ = sender.send(result);
            });
            let reason_ns = NSString::from_str(reason);
            unsafe {
                let _: () = msg_send![
                    &*context,
                    evaluatePolicy: policy,
                    localizedReason: &*reason_ns,
                    reply: &*handler
                ];
            }
            match receiver.recv_timeout(AUTH_WAIT) {
                Ok(result) => result,
                Err(_) => {
                    unsafe {
                        let _: () = msg_send![&*context, invalidate];
                    }
                    PluginBiometricsResult { verified: false, error: Some("cancelled".to_owned()) }
                }
            }
        })
    }
}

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
) -> Result<PluginBiometricsResult, ServeError> {
    const METHOD: &str = "pluginKernel.biometricsAuthenticate";
    check_plugin(METHOD, &plugin)?;
    let reason = check_reason(METHOD, &reason)?;
    let allow_fallback = allow_device_passcode.unwrap_or(true);
    let _waiting = Waiting::take().ok_or_else(|| ServeError::new("busy", "biometrics/v1: another authentication prompt is already open"))?;
    tauri::async_runtime::spawn_blocking(move || platform::authenticate(&reason, allow_fallback))
        .await
        .map_err(|error| ServeError::new("failed", format!("biometrics/v1: authentication task failed: {error}")))
}

#[cfg(test)]
#[path = "biometrics_tests.rs"]
mod tests;
