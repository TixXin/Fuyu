import type { JellyMood } from "./jelly/jellyShape.ts";

const PROVIDER: Record<string, string> = {
  claude: "Claude Code",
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

export function providerName(provider: string): string {
  return PROVIDER[provider] ?? provider;
}

export function lightMood(light: string): JellyMood {
  return MOOD[light] ?? "idle";
}

export function folderName(cwd: string | null | undefined): string | null {
  return cwd?.split(/[\\/]/).filter(Boolean).at(-1) ?? null;
}
