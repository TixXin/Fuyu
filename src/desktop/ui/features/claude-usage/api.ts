import { invoke } from "@tauri-apps/api/core";
import type { AgentUsage, HoverProviderId, HoverUsage } from "../../lib/agent-usage/types";

export function refreshClaudeUsage() {
  return invoke<void>("refresh_claude_usage");
}

export type PlanProvider = "glm" | "kimi";

export function getPlanUsage(provider: PlanProvider, refresh = false) {
  return invoke<AgentUsage>("get_plan_usage", { provider, refresh });
}

export function getAntigravityUsage(refresh = false) {
  return invoke<AgentUsage>("get_antigravity_usage", { refresh });
}

export function getCursorUsage(refresh = false) {
  return invoke<AgentUsage>("get_cursor_usage", { refresh });
}

export type { DshWallet, HoverProviderId, HoverUsage, WorkbuddyCredits } from "../../lib/agent-usage/types";

export function getHoverUsage(provider: HoverProviderId, refresh = false) {
  return invoke<HoverUsage>("get_hover_usage", { provider, refresh });
}

export type GlmPlatform = "bigmodel" | "zai";

export type PlanKeyState = { saved: boolean; platform: GlmPlatform | null };

export function setPlanKey(provider: PlanProvider, key: string, platform: GlmPlatform | null = null) {
  return invoke<boolean>("set_plan_key", { provider, key, platform });
}

export function getPlanKey(provider: PlanProvider) {
  return invoke<PlanKeyState>("get_plan_key", { provider });
}

export function hasPlanConfigKey(provider: PlanProvider) {
  return invoke<boolean>("has_plan_config_key", { provider });
}
