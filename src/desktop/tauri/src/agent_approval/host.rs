use fuyu_kernel::agent_approval::{
    host::{
        host_clear_grant, host_decide, host_grant_status, host_list, host_watch, on_host_disconnected,
        HostApprovalDecideResult, HostApprovalGrantClear, HostApprovalGrantStatus, HostApprovalList,
        HostApprovalWatch,
    },
    Answers, ApprovalServeError,
};
use plugin_base::{host_service, ServeError};

pub(super) fn to_serve_error(error: ApprovalServeError) -> ServeError {
    ServeError::new(error.code, error.message)
}

#[host_service("approvals.list")]
fn list_for_host() -> Result<HostApprovalList, ServeError> {
    host_list().map_err(to_serve_error)
}

#[host_service("approvals.decide")]
fn decide_for_host(
    plugin_id: String,
    display_name: String,
    id: u64,
    decision: String,
    message: Option<String>,
    session_allow_id: Option<String>,
    answers: Option<Answers>,
) -> Result<HostApprovalDecideResult, ServeError> {
    host_decide(&plugin_id, &display_name, id, &decision, message, session_allow_id, answers).map_err(to_serve_error)
}

#[host_service("approvals.watch")]
fn watch_for_host(call: &plugin_base::Call, watching: bool, seq: Option<u64>) -> Result<HostApprovalWatch, ServeError> {
    let connection_id = call.connection_id();
    let (needs_hook, result) = host_watch(connection_id, call.peer_gone(), watching, seq).map_err(to_serve_error)?;
    if needs_hook {
        call.on_peer_gone(move || on_host_disconnected(connection_id));
    }
    Ok(result)
}

#[host_service("approvals.grantStatus")]
fn grant_status_for_host(plugin_id: String) -> Result<HostApprovalGrantStatus, ServeError> {
    host_grant_status(&plugin_id).map_err(to_serve_error)
}

#[host_service("approvals.clearGrant")]
fn clear_grant_for_host(plugin_id: String) -> Result<HostApprovalGrantClear, ServeError> {
    host_clear_grant(&plugin_id).map_err(to_serve_error)
}
