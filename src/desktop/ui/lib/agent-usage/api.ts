import { invoke } from "@tauri-apps/api/core";
import type { WorkbuddyBalance } from "./types";

export function refreshClaudeUsage() {
  return invoke<number | null>("refresh_claude_usage");
}

export function getWorkbuddyBalance(refresh = false) {
  return invoke<WorkbuddyBalance | null>("get_workbuddy_balance", { refresh });
}
