pub mod commands;
pub mod import;
pub mod store;

use std::collections::BTreeMap;

use serde::Serialize;

pub use import::{apply, collect, Candidate, McpImportResult};
pub use store::{
    unix_millis, valid_plugin_id, FieldKind, McpAuditEntry, McpAuditOutcome, McpFieldInput, McpFieldView,
    McpServerInput, McpServerView, McpTransport, Store, SystemVault, Vault, FILE_NAME, VAULT_SERVICE,
};

pub const HOST_CHANGED_EVENT: &str = "mcpClient.changed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpServeError {
    pub code: &'static str,
    pub message: String,
}

impl McpServeError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostMcpServer {
    pub id: String,
    pub name: String,
    pub transport: McpTransport,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct HostMcpServers {
    pub servers: Vec<HostMcpServer>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-rs", ts(rename_all = "camelCase"))]
pub struct HostMcpConnection {
    pub id: String,
    pub name: String,
    pub transport: McpTransport,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    pub url: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct HostMcpRecorded {
    pub recorded: bool,
}

pub fn checked_plugin(plugin_id: &str, restricted: Option<bool>) -> Result<&str, McpServeError> {
    let plugin_id = plugin_id.trim();
    if !valid_plugin_id(plugin_id) {
        return Err(McpServeError::new("bad-params", "mcp.client/v1 needs the calling plugin's id."));
    }
    if restricted.unwrap_or(false) {
        return Err(McpServeError::new("forbidden", "A plugin installed by hand or not trusted cannot use mcp.client/v1."));
    }
    Ok(plugin_id)
}

pub fn usable_servers(store: &Store, plugin_id: &str) -> HostMcpServers {
    HostMcpServers {
        servers: store
            .usable(plugin_id)
            .into_iter()
            .map(|server| HostMcpServer { id: server.id.clone(), name: server.name.clone(), transport: server.transport })
            .collect(),
    }
}

pub fn connection(
    store: &Store,
    vault: &dyn Vault,
    plugin_id: &str,
    server_id: &str,
    path: Option<String>,
) -> Result<HostMcpConnection, McpServeError> {
    let Some(server) = store.usable(plugin_id).into_iter().find(|server| server.id == server_id) else {
        return Err(McpServeError::new(
            "not-granted",
            "The user has not switched this MCP server on for the plugin, or it is off.",
        ));
    };
    let values = |kind| {
        store
            .field_values(vault, server, kind)
            .map_err(|error| McpServeError::new("connect-failed", format!("Could not read the server's secrets: {}", error.code())))
    };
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

pub fn record_audit(
    store: &mut Store,
    plugin_id: &str,
    server: String,
    tool: String,
    outcome: McpAuditOutcome,
) -> HostMcpRecorded {
    let tool: String = tool.chars().take(128).collect();
    let name = store.server(&server).map(|item| item.name.clone());
    let Some(server_name) = name else {
        return HostMcpRecorded { recorded: false };
    };
    store.record(McpAuditEntry {
        at: unix_millis(),
        plugin_id: plugin_id.to_owned(),
        server_id: server,
        server_name,
        tool,
        outcome,
    });
    HostMcpRecorded { recorded: true }
}

#[cfg(test)]
mod tests;
