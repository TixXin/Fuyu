import type { AgentConfigDirEntry } from "../../../src/desktop/ui/features/agent-status/config-dirs/api";

const INITIAL: AgentConfigDirEntry[] = [
  {
    provider: "claudeCode",
    overridePath: null,
    effectivePath: "C:\\Users\\demo\\.claude",
    defaultPath: "C:\\Users\\demo\\.claude",
    envVar: "CLAUDE_CONFIG_DIR",
    source: "default",
    exists: true,
  },
  {
    provider: "codex",
    overridePath: null,
    effectivePath: "D:\\env\\codex",
    defaultPath: "C:\\Users\\demo\\.codex",
    envVar: "CODEX_HOME",
    source: "env",
    exists: true,
  },
  {
    provider: "antigravity",
    overridePath: null,
    effectivePath: "C:\\Users\\demo\\.gemini",
    defaultPath: "C:\\Users\\demo\\.gemini",
    envVar: null,
    source: "default",
    exists: false,
  },
  {
    provider: "cursor",
    overridePath: null,
    effectivePath: "C:\\Users\\demo\\.cursor",
    defaultPath: "C:\\Users\\demo\\.cursor",
    envVar: null,
    source: "default",
    exists: false,
  },
];

let entries: AgentConfigDirEntry[] = INITIAL.map((item) => ({ ...item }));
export const configDirCalls: { command: string; provider?: string; path?: string | null }[] = [];

export function agentConfigDirsMock(command: string, args: Record<string, unknown>): AgentConfigDirEntry[] {
  if (command === "get_agent_config_dirs") {
    return entries.map((item) => ({ ...item }));
  }
  if (command === "set_agent_config_dir") {
    const provider = String(args.provider ?? "");
    const raw = typeof args.path === "string" ? args.path.trim() : null;
    configDirCalls.push({ command, provider, path: raw });
    if (raw && !/^(?:[A-Za-z]:\\|\/|~)/.test(raw)) {
      throw { code: "agentConfigDirs.notAbsolute", message: "Enter a full folder path." };
    }
    entries = entries.map((item) => {
      if (item.provider !== provider) return item;
      if (!raw) {
        const base = INITIAL.find((init) => init.provider === provider)!;
        return { ...base };
      }
      return {
        ...item,
        overridePath: raw,
        effectivePath: raw,
        source: "override",
        exists: raw.includes("work"),
      };
    });
    if (raw?.includes("stuck")) {
      throw { code: "agentConfigDirs.oldHooks", message: "Old hooks left.", args: { path: "D:\\work\\claude-alt" } };
    }
    return entries.map((item) => ({ ...item }));
  }
  if (command === "reset_agent_config_dirs") {
    configDirCalls.push({ command });
    entries = INITIAL.map((item) => ({ ...item }));
    return entries.map((item) => ({ ...item }));
  }
  return entries.map((item) => ({ ...item }));
}
