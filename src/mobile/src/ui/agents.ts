import { firstParam } from "../core/routeParams.ts";
import type { TextKey } from "../i18n/zh.ts";
import type { JellyMood } from "./jelly/jellyShape.ts";

const PROVIDER: Record<string, string> = {
  claude: "Claude Code",
  claudeCode: "Claude Code",
  codex: "Codex",
  cursor: "Cursor",
  gemini: "Gemini CLI",
  grok: "Grok",
  opencode: "OpenCode",
  qwen: "Qwen Code",
  kimi: "Kimi",
  antigravity: "Antigravity",
};

const MOOD: Record<string, JellyMood> = { needs: "waiting", yourTurn: "waiting", working: "running", failed: "failed", stale: "stale", done: "done" };

const STATE: Record<string, TextKey> = { needs: "stateNeeds", yourTurn: "stateYourTurn", working: "stateWorking", failed: "stateFailed", stale: "stateStale", done: "stateDone" };

export function lightKey(light: string): TextKey | null {
  return STATE[light] ?? null;
}

export function providerName(provider: string): string {
  return PROVIDER[provider] ?? provider;
}

export function lightMood(light: string): JellyMood {
  return MOOD[light] ?? "idle";
}

export function folderName(cwd: unknown): string | null {
  const safe = firstParam(cwd, 512);
  return safe?.split(/[\\/]/).filter(Boolean).at(-1) ?? null;
}
