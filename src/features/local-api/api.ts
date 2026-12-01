import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

const DOCS_URL = "https://github.com/TixXin/fuyu/blob/main/docs/features/local-api.md";

export type LocalApiInfo = {
  running: boolean;
  url: string;
  configPath: string;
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

export const LOCAL_API_ACTIVITIES_EVENT = "local-api-activities";

export function getLocalApiActivities() {
  return invoke<unknown>("get_local_api_activities");
}

export function pressLocalApiActivity(sender: string, id: string, button: string) {
  return invoke<void>("press_local_api_activity", { sender, id, button });
}

export function listenLocalApiActivities(handler: (payload: unknown) => void): Promise<UnlistenFn> {
  return listen<unknown>(LOCAL_API_ACTIVITIES_EVENT, (event) => handler(event.payload));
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
