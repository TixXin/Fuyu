import { invoke } from "@tauri-apps/api/core";

export type McpTransport = "stdio" | "http";

export type McpFieldView = {
  name: string;
  value: string | null;
  secret: boolean;
};

export type McpServerView = {
  id: string;
  name: string;
  enabled: boolean;
  transport: McpTransport;
  command: string | null;
  args: string[];
  cwd: string | null;
  env: McpFieldView[];
  url: string | null;
  headers: McpFieldView[];
  source: string | null;
  plugins: string[];
};

export type McpFieldInput = {
  name: string;
  value: string | null;
  secret: boolean;
};

export type McpServerInput = {
  id: string | null;
  name: string;
  enabled: boolean;
  transport: McpTransport;
  command: string | null;
  args: string[];
  cwd: string | null;
  env: McpFieldInput[];
  url: string | null;
  headers: McpFieldInput[];
};

export type McpImportResult = {
  added: string[];
  skipped: string[];
  sources: string[];
};

export type McpAuditOutcome = "succeeded" | "toolError" | "failed" | "denied";

export type McpAuditEntry = {
  at: number;
  pluginId: string;
  serverId: string;
  serverName: string;
  tool: string;
  outcome: McpAuditOutcome;
};

export function getMcpServers() {
  return invoke<McpServerView[]>("get_mcp_servers");
}

export function saveMcpServer(server: McpServerInput) {
  return invoke<McpServerView[]>("save_mcp_server", { server });
}

export function deleteMcpServer(id: string) {
  return invoke<McpServerView[]>("delete_mcp_server", { id });
}

export function importMcpServers() {
  return invoke<McpImportResult>("import_mcp_servers");
}

export function setMcpServerGrant(pluginId: string, serverId: string, granted: boolean) {
  return invoke<McpServerView[]>("set_mcp_server_grant", { pluginId, serverId, granted });
}

export function revokeMcpServerGrants(pluginId: string) {
  return invoke<McpServerView[]>("revoke_mcp_server_grants", { pluginId });
}

export function getMcpAudit(pluginId: string | null) {
  return invoke<McpAuditEntry[]>("get_mcp_audit", { pluginId });
}
