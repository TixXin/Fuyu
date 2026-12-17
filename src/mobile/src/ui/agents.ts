import { firstParam } from "../core/routeParams.ts";
import type { TextKey } from "../i18n/zh.ts";
import type { JellyMood } from "./jelly/jellyShape.ts";

export type BrandKey =
  | "claudeCode"
  | "codex"
  | "antigravity"
  | "cursor"
  | "copilot"
  | "opencode"
  | "qwen"
  | "kimiCode"
  | "trae"
  | "qoder"
  | "droid"
  | "dsh"
  | "grok"
  | "mimo"
  | "zcode"
  | "workbuddy"
  | "codebuddy"
  | "doubao"
  | "hermes"
  | "pi";

const PROVIDER: Record<string, string> = {
  claude: "Claude Code",
  claudeCode: "Claude Code",
  "claude-code": "Claude Code",
  codex: "Codex",
  antigravity: "Antigravity",
  agy: "Antigravity",
  cursor: "Cursor",
  glm: "GLM",
  openrouter: "OpenRouter",
  newapi: "New API",
  sub2api: "Sub2API",
  copilot: "Copilot",
  gemini: "Gemini CLI",
  grok: "Grok",
  opencode: "OpenCode",
  qwen: "Qwen Code",
  kimi: "Kimi Code",
  kimiCode: "Kimi Code",
  "kimi-code": "Kimi Code",
  trae: "Trae",
  traeCn: "Trae CN",
  qoder: "Qoder",
  droid: "Droid",
  dsh: "DeepSeek Harness",
  mimo: "MiMo",
  zcode: "ZCode",
  workbuddy: "WorkBuddy",
  codebuddy: "CodeBuddy",
  doubao: "Doubao",
  hermes: "Hermes",
  pi: "Pi",
};

const BRAND_ALIAS: Record<string, BrandKey> = {
  claude: "claudeCode",
  claudecode: "claudeCode",
  "claude-code": "claudeCode",
  codex: "codex",
  antigravity: "antigravity",
  agy: "antigravity",
  cursor: "cursor",
  copilot: "copilot",
  opencode: "opencode",
  qwen: "qwen",
  qwencode: "qwen",
  "qwen-code": "qwen",
  kimi: "kimiCode",
  kimicode: "kimiCode",
  "kimi-code": "kimiCode",
  trae: "trae",
  traecn: "trae",
  "trae-cn": "trae",
  qoder: "qoder",
  droid: "droid",
  dsh: "dsh",
  grok: "grok",
  mimo: "mimo",
  zcode: "zcode",
  workbuddy: "workbuddy",
  codebuddy: "codebuddy",
  doubao: "doubao",
  hermes: "hermes",
  pi: "pi",
};

const MOOD: Record<string, JellyMood> = { needs: "waiting", yourTurn: "waiting", working: "running", failed: "failed", stale: "stale", done: "done" };

const STATE: Record<string, TextKey> = { needs: "stateNeeds", yourTurn: "stateYourTurn", working: "stateWorking", failed: "stateFailed", stale: "stateStale", done: "stateDone" };

export function lightKey(light: string): TextKey | null {
  return STATE[light] ?? null;
}

export function providerName(provider: string): string {
  return PROVIDER[provider] ?? provider;
}

export function providerBrandKey(provider: string): BrandKey | null {
  const key = provider.trim().toLowerCase();
  return BRAND_ALIAS[key] ?? null;
}

export function lightMood(light: string): JellyMood {
  return MOOD[light] ?? "idle";
}

export function folderName(cwd: unknown): string | null {
  const safe = firstParam(cwd, 512);
  return safe?.split(/[\\/]/).filter(Boolean).at(-1) ?? null;
}
