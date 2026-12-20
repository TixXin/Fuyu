use plugin_base::{host_service, ServeError};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::control::{
    ControlInterruptResult, ControlProbe, ControlSendResult,
};
use fuyu_kernel::agent_status::control::{
    interrupt_in, probe_in, send_l1_in, validate_identity, validate_send_inputs, ControlDirs,
};

use super::host::{dirs, switched_on, to_serve_error};
use crate::system::windows_home_dir;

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
    Ok(probe_in(&home_dir, &app_dir, &agent_dir, &provider, &session_id))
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
    Ok(send_l1_in(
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
