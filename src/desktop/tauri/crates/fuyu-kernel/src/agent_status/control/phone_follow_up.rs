use crate::plugin_kernel::mobile_new_session_grants::{
    MobileNewSessionStore, PairedDeviceRecord, MAX_RUNNING,
};

use super::ControlSendResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowUpGate {
    NotPhoneSession,
    PhoneSession { device_id: String, permission_mode: String },
}

pub fn gate_follow_up(
    store: &MobileNewSessionStore,
    paired_book: Option<&[PairedDeviceRecord]>,
    provider: &str,
    session_id: &str,
    permission_mode: Option<&str>,
    running_count: usize,
) -> Result<FollowUpGate, ControlSendResult> {
    let Some(record) = store.phone_session(provider, session_id) else {
        return Ok(FollowUpGate::NotPhoneSession);
    };
    if !store.grant().enabled {
        return Err(ControlSendResult::rejected(
            "NEW_SESSION_NOT_ALLOWED",
            "Starting or continuing phone-started sessions is turned off on this computer.",
        ));
    }
    let owner_still_trusted = store
        .is_device_authorized(&record.device_id, paired_book)
        .is_some_and(|paired| {
            record.fingerprint.is_empty()
                || (paired.fingerprint == record.fingerprint && paired.paired_at == record.paired_at)
        });
    if !owner_still_trusted {
        return Err(ControlSendResult::rejected(
            "DEVICE_NOT_ALLOWED",
            "The phone that started this session is no longer allowed to start sessions on this computer.",
        ));
    }
    let mode = permission_mode
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("default");
    if !store.grant().max_permission_mode.allows(mode) {
        return Err(ControlSendResult::rejected(
            "PERMISSION_MODE_NOT_ALLOWED",
            "The requested permission mode exceeds the computer's limit for phone-started sessions.",
        ));
    }
    if running_count.saturating_add(store.in_flight_count()) >= MAX_RUNNING {
        return Err(ControlSendResult::rejected(
            "TOO_MANY_RUNNING",
            "Too many phone-started sessions are already running on this computer.",
        ));
    }
    Ok(FollowUpGate::PhoneSession {
        device_id: record.device_id.clone(),
        permission_mode: mode.to_owned(),
    })
}
