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
