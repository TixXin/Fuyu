use fuyu_kernel::mcp_client::{
    checked_plugin, connection, record_audit, usable_servers, HostMcpConnection, HostMcpRecorded, HostMcpServers,
    McpAuditOutcome, McpServeError, SystemVault,
};
use plugin_base::{host_service, ServeError};

use super::with_store;

fn to_serve_error(error: McpServeError) -> ServeError {
    ServeError::new(error.code, error.message)
}

#[cfg(unix)]
fn child_path() -> Option<String> {
    crate::cc_connect::locate::child_path().into_string().ok()
}

#[cfg(not(unix))]
fn child_path() -> Option<String> {
    None
}

#[host_service("mcpClient.servers")]
fn host_servers(plugin_id: String, restricted: Option<bool>) -> Result<HostMcpServers, ServeError> {
    let plugin_id = checked_plugin(&plugin_id, restricted).map_err(to_serve_error)?;
    Ok(with_store(|store| usable_servers(store, plugin_id)))
}

#[host_service("mcpClient.connect", timeout_ms = 30_000)]
fn host_connect(plugin_id: String, restricted: Option<bool>, server: String) -> Result<HostMcpConnection, ServeError> {
    let plugin_id = checked_plugin(&plugin_id, restricted).map_err(to_serve_error)?;
    let path = child_path();
    with_store(|store| connection(store, &SystemVault, plugin_id, &server, path)).map_err(to_serve_error)
}

#[host_service("mcpClient.record")]
fn host_record(plugin_id: String, server: String, tool: String, outcome: McpAuditOutcome) -> Result<HostMcpRecorded, ServeError> {
    let plugin_id = checked_plugin(&plugin_id, None).map_err(to_serve_error)?;
    Ok(with_store(|store| record_audit(store, plugin_id, server, tool, outcome)))
}
