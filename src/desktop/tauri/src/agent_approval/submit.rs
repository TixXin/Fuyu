use fuyu_kernel::agent_approval::submit::{host_submit, HostApprovalSubmitted, SubmitInput};
use plugin_base::{host_service, ServeError};
use serde_json::Value;

use super::host::to_serve_error;

#[host_service("approvals.submit")]
fn submit_for_host(
    plugin_id: String,
    display_name: String,
    agent: String,
    session_id: String,
    cwd: Option<String>,
    tool_name: String,
    tool_input: Value,
) -> Result<HostApprovalSubmitted, ServeError> {
    host_submit(SubmitInput {
        plugin_id,
        display_name,
        agent,
        session_id,
        cwd,
        tool_name,
        tool_input,
    })
    .map_err(to_serve_error)
}
