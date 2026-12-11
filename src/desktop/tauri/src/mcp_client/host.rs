use std::collections::BTreeMap;

use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::store::{FieldKind, McpAuditEntry, McpAuditOutcome, McpTransport, Store};
use super::with_store;
use crate::plugin_kernel::secrets::{SystemVault, Vault};
use crate::plugin_kernel::system_control_grants::{unix_millis, valid_plugin_id};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostMcpServer {
    id: String,
    name: String,
    transport: McpTransport,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostMcpServers {
    pub(crate) servers: Vec<HostMcpServer>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct HostMcpConnection {
    id: String,
    name: String,
    transport: McpTransport,
    command: Option<String>,
    args: Vec<String>,
    cwd: Option<String>,
    env: BTreeMap<String, String>,
    url: Option<String>,
    headers: BTreeMap<String, String>,
    path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct HostMcpRecorded {
    recorded: bool,
}

fn checked_plugin(plugin_id: &str, restricted: Option<bool>) -> Result<&str, ServeError> {
    let plugin_id = plugin_id.trim();
    if !valid_plugin_id(plugin_id) {
        return Err(ServeError::new("bad-params", "mcp.client/v1 needs the calling plugin's id."));
    }
    if restricted.unwrap_or(false) {
        return Err(ServeError::new("forbidden", "A plugin installed by hand or not trusted cannot use mcp.client/v1."));
    }
    Ok(plugin_id)
}

pub(crate) fn usable_servers(store: &Store, plugin_id: &str) -> HostMcpServers {
    HostMcpServers {
        servers: store
            .usable(plugin_id)
            .into_iter()
            .map(|server| HostMcpServer { id: server.id.clone(), name: server.name.clone(), transport: server.transport })
            .collect(),
    }
}

pub(crate) fn connection(store: &Store, vault: &dyn Vault, plugin_id: &str, server_id: &str, path: Option<String>) -> Result<HostMcpConnection, ServeError> {
    let Some(server) = store.usable(plugin_id).into_iter().find(|server| server.id == server_id) else {
        return Err(ServeError::new("not-granted", "The user has not switched this MCP server on for the plugin, or it is off."));
    };
    let values = |kind| store.field_values(vault, server, kind).map_err(|error| ServeError::new("connect-failed", format!("Could not read the server's secrets: {}", error.code())));
    let stdio = server.transport == McpTransport::Stdio;
    Ok(HostMcpConnection {
        id: server.id.clone(),
        name: server.name.clone(),
        transport: server.transport,
        command: server.command.clone(),
        args: server.args.clone(),
        cwd: server.cwd.clone(),
        env: if stdio { values(FieldKind::Env)? } else { BTreeMap::new() },
        url: server.url.clone(),
        headers: if stdio { BTreeMap::new() } else { values(FieldKind::Header)? },
        path: if stdio { path } else { None },
    })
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
    let plugin_id = checked_plugin(&plugin_id, restricted)?;
    Ok(with_store(|store| usable_servers(store, plugin_id)))
}

#[host_service("mcpClient.connect", timeout_ms = 30_000)]
fn host_connect(plugin_id: String, restricted: Option<bool>, server: String) -> Result<HostMcpConnection, ServeError> {
    let plugin_id = checked_plugin(&plugin_id, restricted)?;
    let path = child_path();
    with_store(|store| connection(store, &SystemVault, plugin_id, &server, path))
}

#[host_service("mcpClient.record")]
fn host_record(plugin_id: String, server: String, tool: String, outcome: McpAuditOutcome) -> Result<HostMcpRecorded, ServeError> {
    let plugin_id = checked_plugin(&plugin_id, None)?;
    let tool: String = tool.chars().take(128).collect();
    with_store(|store| {
        let name = store.server(&server).map(|item| item.name.clone());
        let Some(server_name) = name else {
            return Ok(HostMcpRecorded { recorded: false });
        };
        store.record(McpAuditEntry { at: unix_millis(), plugin_id: plugin_id.to_owned(), server_id: server, server_name, tool, outcome });
        Ok(HostMcpRecorded { recorded: true })
    })
}
