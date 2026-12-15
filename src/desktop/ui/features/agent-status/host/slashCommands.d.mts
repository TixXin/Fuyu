import type { AgentSlashCommand } from "@fuyu/plugin-services";

export declare const CLAUDE_BUILTIN_SLASH_COMMANDS: readonly AgentSlashCommand[];
export declare function isClaudeProvider(provider: unknown): boolean;
export declare function extractFirstLineDescription(headText: string): string;
export declare function readClaudeSlashCommands(options?: {
  cwd?: string | null;
  homeDir?: string | null;
  claudeConfigDir?: string | null;
}): AgentSlashCommand[];
