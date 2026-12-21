use std::sync::PoisonError;

use plugin_base::{host_service, ServeError};
use serde::Serialize;

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::control::{
    ControlInterruptResult, ControlProbe, ControlSendResult, NewSessionOptionsResult,
    StartSessionResult,
};
use fuyu_kernel::{
    agent_status::control::{
        interrupt_in, new_session_log_for_phone, new_session_options_in, probe_in_with_store,
        send_l1_in_static, start_session_in, stop_mobile_new_sessions_for_device, validate_identity,
        validate_send_inputs, ControlDirs, StartSessionRequest,
    },
    plugin_kernel::mobile_new_session_grants::PhoneNewSessionLogEntry,
};

use super::host::{dirs, switched_on, to_serve_error};
use crate::{
    plugin_kernel::{mobile_new_session, system_control_grants::unix_millis},
    system::windows_home_dir,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostForgetMobileDevice {
    pub(super) removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostNewSessionLog {
    pub(super) entries: Vec<PhoneNewSessionLogEntry>,
}

#[cfg(target_os = "macos")]
pub(super) struct DesktopSendGuard;

#[cfg(target_os = "macos")]
static DESKTOP_SENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
impl Drop for DesktopSendGuard {
    fn drop(&mut self) {
        DESKTOP_SENDING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(target_os = "macos")]
pub(super) fn try_lock_desktop_send() -> Option<DesktopSendGuard> {
    (!DESKTOP_SENDING.swap(true, std::sync::atomic::Ordering::SeqCst)).then_some(DesktopSendGuard)
}

#[host_service("agents.control.probe")]
pub(crate) fn probe(provider: String, session_id: String) -> Result<ControlProbe, ServeError> {
    switched_on()?;
    validate_identity("agents.control.probe", &provider, &session_id).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(probe_in_with_store(
        mobile_new_session::store(),
        &home_dir,
        &app_dir,
        &agent_dir,
        &provider,
        &session_id,
    ))
}

#[host_service("agents.control.sendL1")]
pub(crate) fn send_l1(
    provider: String,
    session_id: String,
    text: String,
    effort: Option<String>,
    model: Option<String>,
    permission_mode: Option<String>,
) -> Result<ControlSendResult, ServeError> {
    switched_on()?;
    validate_send_inputs(
        "agents.control.sendL1",
        &provider,
        &session_id,
        &text,
        effort.as_deref(),
        model.as_deref(),
        permission_mode.as_deref(),
    )
    .map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(send_l1_in_static(
        mobile_new_session::store(),
        ControlDirs {
            home: &home_dir,
            app: &app_dir,
            agent: &agent_dir,
        },
        &provider,
        &session_id,
        &text,
        effort.as_deref(),
        model.as_deref(),
        permission_mode.as_deref(),
    ))
}

#[host_service("agents.control.interrupt")]
pub(crate) fn interrupt(provider: String, session_id: String) -> Result<ControlInterruptResult, ServeError> {
    switched_on()?;
    validate_identity("agents.control.interrupt", &provider, &session_id).map_err(to_serve_error)?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    Ok(interrupt_in(
        ControlDirs {
            home: &home_dir,
            app: &app_dir,
            agent: &agent_dir,
        },
        &provider,
        &session_id,
    ))
}

#[host_service("agents.control.newSessionOptions")]
pub(crate) fn new_session_options(device_id: String) -> Result<NewSessionOptionsResult, ServeError> {
    switched_on()?;
    let (app_dir, _agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let guard = mobile_new_session::store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(new_session_options_in(&guard, &home_dir, &app_dir, &device_id))
}

#[host_service("agents.control.startSession", timeout_ms = 20_000)]
#[expect(clippy::too_many_arguments, reason = "IPC parameters match agents.control.startSession contract")]
pub(crate) fn start_session(
    device_id: String,
    paired_name: String,
    dir_id: String,
    provider: String,
    text: String,
    permission_mode: Option<String>,
    effort: Option<String>,
    client_id: String,
) -> Result<StartSessionResult, ServeError> {
    switched_on()?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let req = StartSessionRequest {
        device_id,
        paired_name,
        dir_id,
        provider,
        text,
        permission_mode,
        effort,
        client_id,
    };
    let result = start_session_in(
        mobile_new_session::store(),
        ControlDirs {
            home: &home_dir,
            app: &app_dir,
            agent: &agent_dir,
        },
        req,
        unix_millis(),
    );
    if result.accepted {
        if let (Some(provider), Some(session_id)) = (result.provider.as_deref(), result.session_id.as_deref()) {
            let dir_label = result.dir_label.as_deref().unwrap_or("");
            let safe_name = result.paired_name.as_deref().unwrap_or("");
            mobile_new_session::notify_session_started(safe_name, dir_label, provider, session_id);
        }
    }
    Ok(result)
}

#[host_service("agents.control.forgetMobileDevice")]
pub(crate) fn forget_mobile_device(device_id: String) -> Result<HostForgetMobileDevice, ServeError> {
    let _ = stop_mobile_new_sessions_for_device(&device_id);
    let (removed, grant) = {
        let mut guard = mobile_new_session::store().lock().unwrap_or_else(PoisonError::into_inner);
        let removed = guard
            .forget_device(&device_id, unix_millis())
            .map_err(|error| ServeError::new("failed", error))?;
        (removed, guard.grant().clone())
    };
    if removed {
        mobile_new_session::broadcast_grant(&grant);
    }
    Ok(HostForgetMobileDevice { removed })
}

#[host_service("agents.control.newSessionLog")]
pub(crate) fn new_session_log(device_id: String, limit: Option<u32>) -> Result<HostNewSessionLog, ServeError> {
    switched_on()?;
    let (app_dir, _agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let max = limit.unwrap_or(20).clamp(1, 50) as usize;
    let guard = mobile_new_session::store().lock().unwrap_or_else(PoisonError::into_inner);
    Ok(HostNewSessionLog {
        entries: new_session_log_for_phone(&guard, &home_dir, &app_dir, &device_id, max),
    })
}
