use std::sync::{Mutex, PoisonError};

use objc2_core_foundation::CFString;

use crate::system::keep_awake::KeepAwakeLevel;

const IOPM_ASSERTION_LEVEL_ON: u32 = 255;
const REASON: &str = "Fuyu Keep Awake";

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: *const CFString,
        assertion_level: u32,
        assertion_name: *const CFString,
        assertion_id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(assertion_id: u32) -> i32;
}

static ACTIVE: Mutex<Option<(u32, KeepAwakeLevel)>> = Mutex::new(None);

pub(crate) fn assertion_type_name(level: KeepAwakeLevel) -> Option<&'static str> {
    match level {
        KeepAwakeLevel::Off => None,
        KeepAwakeLevel::System => Some("PreventUserIdleSystemSleep"),
        KeepAwakeLevel::Display => Some("PreventUserIdleDisplaySleep"),
    }
}

pub(crate) fn apply(level: KeepAwakeLevel) -> Result<(), String> {
    let mut guard = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.map(|(_, current)| current) == Some(level) || (level == KeepAwakeLevel::Off && guard.is_none()) {
        return Ok(());
    }
    let next = if let Some(kind) = assertion_type_name(level) {
        let cf_type = CFString::from_str(kind);
        let cf_reason = CFString::from_str(REASON);
        let mut id: u32 = 0;
        let result = unsafe {
            IOPMAssertionCreateWithName(
                (&*cf_type) as *const CFString,
                IOPM_ASSERTION_LEVEL_ON,
                (&*cf_reason) as *const CFString,
                &mut id,
            )
        };
        if result != 0 {
            return Err(format!("IOPMAssertionCreateWithName failed with status {result}."));
        }
        Some((id, level))
    } else {
        None
    };
    if let Some((old_id, _)) = guard.take() {
        let _ = unsafe { IOPMAssertionRelease(old_id) };
    }
    *guard = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_levels_to_iopm_assertion_types() {
        assert_eq!(assertion_type_name(KeepAwakeLevel::Off), None);
        assert_eq!(assertion_type_name(KeepAwakeLevel::System), Some("PreventUserIdleSystemSleep"));
        assert_eq!(assertion_type_name(KeepAwakeLevel::Display), Some("PreventUserIdleDisplaySleep"));
    }
}
