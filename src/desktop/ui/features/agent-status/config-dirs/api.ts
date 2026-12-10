import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export type ConfigDirSource = "override" | "env" | "default";

export type AgentConfigDirEntry = {
  provider: string;
  overridePath: string | null;
  effectivePath: string;
  defaultPath: string;
  envVar: string | null;
  source: ConfigDirSource;
  exists: boolean;
};

export function getAgentConfigDirs() {
  return invoke<AgentConfigDirEntry[]>("get_agent_config_dirs");
}

export function setAgentConfigDir(provider: string, path: string | null) {
  return invoke<AgentConfigDirEntry[]>("set_agent_config_dir", { provider, path });
}

export function resetAgentConfigDirs() {
  return invoke<AgentConfigDirEntry[]>("reset_agent_config_dirs");
}

export async function pickAgentConfigDir(title?: string, defaultPath?: string): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false, title, defaultPath });
  return typeof picked === "string" ? picked : null;
}
