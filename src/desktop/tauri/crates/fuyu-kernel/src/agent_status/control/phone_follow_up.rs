use std::{
    path::Path,
    process::Child,
    sync::{Mutex, PoisonError},
};

use crate::{
    agent_status::transcript,
    plugin_kernel::mobile_new_session_grants::{
        read_paired_device_book, MobileNewSessionStore, NewSessionPermissionCap, PairedDeviceRecord, MAX_RUNNING,
    },
};

use super::{
    interrupt,
    l1::{self, ControlDirs},
    ControlProbe, ControlSendResult,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowUpGate {
    NotPhoneSession,
    PhoneSession { device_id: String, permission_mode: String },
}

pub struct FollowUpInFlightGuard<'a> {
    store: &'a Mutex<MobileNewSessionStore>,
    token: u64,
}

impl Drop for FollowUpInFlightGuard<'_> {
    fn drop(&mut self) {
        let mut guard = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        guard.release_in_flight(self.token);
    }
}

pub fn phone_permission_cap(
    store: &MobileNewSessionStore,
    provider: &str,
    session_id: &str,
) -> Option<NewSessionPermissionCap> {
    store.phone_session(provider, session_id).map(|_| store.grant().max_permission_mode)
}

pub fn apply_permission_cap(
    modes: Option<Vec<String>>,
    cap: Option<NewSessionPermissionCap>,
) -> Option<Vec<String>> {
    match (modes, cap) {
        (Some(list), Some(limit)) => {
            let filtered: Vec<String> = list.into_iter().filter(|mode| limit.allows(mode)).collect();
            (!filtered.is_empty()).then_some(filtered)
        }
        (other, _) => other,
    }
}

pub fn probe_with_cap(mut probe: ControlProbe, cap: Option<NewSessionPermissionCap>) -> ControlProbe {
    probe.permission_modes = apply_permission_cap(probe.permission_modes, cap);
    probe
}

pub fn probe_in_with_store(
    store: &Mutex<MobileNewSessionStore>,
    home_dir: &Path,
    app_dir: &Path,
    agent_dir: &Path,
    provider: &str,
    session_id: &str,
) -> ControlProbe {
    let cap = {
        let guard = store.lock().unwrap_or_else(PoisonError::into_inner);
        phone_permission_cap(&guard, provider, session_id)
    };
    probe_with_cap(l1::probe_in(home_dir, app_dir, agent_dir, provider, session_id), cap)
}

pub(super) fn relay_claude_stream(
    provider: &str,
    session_id: &str,
    child: &mut Child,
    alias_store: Option<&'static Mutex<MobileNewSessionStore>>,
) {
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    match alias_store {
        Some(store) => {
            let prov = provider.to_owned();
            let source = session_id.to_owned();
            transcript::start_relay_with_session_observer(provider, session_id, stdout, move |observed| {
                let _ = register_observed_session_alias(store, &prov, &source, observed);
            });
        }
        None => transcript::start_relay(provider, session_id, stdout),
    }
}

#[expect(clippy::too_many_arguments, reason = "agents.control.sendL1 parameters plus the phone new-session store")]
pub fn send_l1_in(
    store: &Mutex<MobileNewSessionStore>,
    dirs: ControlDirs<'_>,
    provider: &str,
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> ControlSendResult {
    send_l1_with(
        store,
        dirs,
        provider,
        session_id,
        permission_mode,
        interrupt::running_mobile_new_session_count,
        |mode, device| l1::send_l1_resolved(dirs, provider, session_id, text, effort, model, mode, device, None),
        |prov, sid| {
            let _ = interrupt::stop_tracked_mobile_new_session(prov, sid);
        },
    )
}

#[expect(clippy::too_many_arguments, reason = "agents.control.sendL1 parameters plus the static phone new-session store")]
pub fn send_l1_in_static(
    store: &'static Mutex<MobileNewSessionStore>,
    dirs: ControlDirs<'_>,
    provider: &str,
    session_id: &str,
    text: &str,
    effort: Option<&str>,
    model: Option<&str>,
    permission_mode: Option<&str>,
) -> ControlSendResult {
    send_l1_with(
        store,
        dirs,
        provider,
        session_id,
        permission_mode,
        interrupt::running_mobile_new_session_count,
        |mode, device| {
            l1::send_l1_resolved(dirs, provider, session_id, text, effort, model, mode, device, device.map(|_| store))
        },
        |prov, sid| {
            let _ = interrupt::stop_tracked_mobile_new_session(prov, sid);
        },
    )
}

#[expect(clippy::too_many_arguments, reason = "testable follow-up harness takes running counter and revoke stopper hooks")]
pub(super) fn send_l1_with(
    store: &Mutex<MobileNewSessionStore>,
    dirs: ControlDirs<'_>,
    provider: &str,
    session_id: &str,
    permission_mode: Option<&str>,
    running_count: impl FnOnce() -> usize,
    run: impl FnOnce(Option<&str>, Option<&str>) -> ControlSendResult,
    stop_on_revoke: impl FnOnce(&str, &str),
) -> ControlSendResult {
    let paired_book = read_paired_device_book(dirs.app).ok();
    match acquire_follow_up(store, paired_book.as_deref(), provider, session_id, permission_mode, running_count) {
        Err(rejected) => rejected,
        Ok((FollowUpGate::NotPhoneSession, _)) => run(permission_mode, None),
        Ok((FollowUpGate::PhoneSession { device_id, permission_mode }, _in_flight)) => {
            let result = run(Some(&permission_mode), Some(&device_id));
            if result.accepted {
                let fresh_book = read_paired_device_book(dirs.app).ok();
                let revoked = {
                    let guard = store.lock().unwrap_or_else(PoisonError::into_inner);
                    is_follow_up_revoked(&guard, fresh_book.as_deref(), provider, session_id)
                };
                if revoked {
                    stop_on_revoke(provider, session_id);
                    return ControlSendResult::rejected(
                        "DEVICE_NOT_ALLOWED",
                        "Authorization was revoked while continuing the session.",
                    );
                }
            }
            result
        }
    }
}

pub fn acquire_follow_up<'a>(
    store: &'a Mutex<MobileNewSessionStore>,
    paired_book: Option<&[PairedDeviceRecord]>,
    provider: &str,
    session_id: &str,
    permission_mode: Option<&str>,
    running_count: impl FnOnce() -> usize,
) -> Result<(FollowUpGate, Option<FollowUpInFlightGuard<'a>>), ControlSendResult> {
    let mut guard = store.lock().unwrap_or_else(PoisonError::into_inner);
    let gate = gate_follow_up(&guard, paired_book, provider, session_id, permission_mode, running_count())?;
    match gate {
        FollowUpGate::NotPhoneSession => Ok((FollowUpGate::NotPhoneSession, None)),
        FollowUpGate::PhoneSession { device_id, permission_mode } => {
            let token = guard.reserve_in_flight(&device_id, "");
            drop(guard);
            Ok((
                FollowUpGate::PhoneSession { device_id, permission_mode },
                Some(FollowUpInFlightGuard { store, token }),
            ))
        }
    }
}

pub fn register_observed_session_alias(
    store: &Mutex<MobileNewSessionStore>,
    provider: &str,
    source_session_id: &str,
    observed_session_id: &str,
) -> bool {
    let trimmed = observed_session_id.trim();
    if trimmed.is_empty() || trimmed == source_session_id || !transcript::valid_session_id(trimmed) {
        return false;
    }
    let mut guard = store.lock().unwrap_or_else(PoisonError::into_inner);
    guard.register_phone_session_alias(provider, source_session_id, trimmed)
}

fn owner_still_trusted(
    store: &MobileNewSessionStore,
    paired_book: Option<&[PairedDeviceRecord]>,
    device_id: &str,
    fingerprint: &str,
    paired_at: i64,
) -> bool {
    store
        .is_device_authorized(device_id, paired_book)
        .is_some_and(|paired| {
            fingerprint.is_empty() || (paired.fingerprint == fingerprint && paired.paired_at == paired_at)
        })
}

fn is_follow_up_revoked(
    store: &MobileNewSessionStore,
    paired_book: Option<&[PairedDeviceRecord]>,
    provider: &str,
    session_id: &str,
) -> bool {
    let Some(record) = store.phone_session(provider, session_id) else {
        return true;
    };
    !store.grant().enabled
        || !owner_still_trusted(store, paired_book, &record.device_id, &record.fingerprint, record.paired_at)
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
    if !owner_still_trusted(store, paired_book, &record.device_id, &record.fingerprint, record.paired_at) {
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
