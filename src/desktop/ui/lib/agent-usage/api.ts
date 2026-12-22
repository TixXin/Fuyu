import { invoke } from "@tauri-apps/api/core";

export function refreshClaudeUsage() {
  return invoke<number | null>("refresh_claude_usage");
}
