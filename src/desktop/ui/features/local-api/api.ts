import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

const DOCS_URL = "https://github.com/TixXin/fuyu/blob/main/docs/features/local-api.md";

export type LocalApiInfo = {
  running: boolean;
  url: string;
  configPath: string;
  outdatedCopy?: string | null;
};

export function getLocalApiInfo() {
  return invoke<LocalApiInfo>("get_local_api_info");
}

export function resetLocalApiToken() {
  return invoke<LocalApiInfo>("reset_local_api_token");
}

export function copyLocalApiToken() {
  return invoke<void>("copy_local_api_token");
}

export function openLocalApiDocs() {
  return openUrl(DOCS_URL);
}

export type McpClient = "claudeCode" | "codex" | "cursor";

export type McpState = "missing" | "installed" | "other";

export type McpClientState = {
  client: McpClient;
  configPath: string;
  detected: boolean;
  state: McpState;
};

export type McpSetup = {
  command: string | null;
  clients: McpClientState[];
};

export function getMcpSetup() {
  return invoke<McpSetup>("get_mcp_setup");
}

export function installMcpClient(client: McpClient) {
  return invoke<McpSetup>("install_mcp_client", { client });
}

export function uninstallMcpClient(client: McpClient) {
  return invoke<McpSetup>("uninstall_mcp_client", { client });
}

export function getLocalApiPluginTools() {
  return invoke<unknown>("get_local_api_plugin_tools");
}
