export type PromptCaps = { channel?: string; canSwitchEffort?: boolean; effortOptions?: string[] };
export type PromptChoice = { effort?: string; model?: string };

const CLAUDE_ALIASES = ["opus", "sonnet", "haiku"];
const MODEL_CHANNELS = new Set(["claude-cli", "codex-cli"]);
const SAFE_MODEL = /^[A-Za-z0-9._/:-]+$/;
const SAFE_EFFORT = /^[A-Za-z0-9_-]+$/;
const remembered = new Map<string, PromptChoice>();

export function isSafeModel(model: string): boolean {
  const value = model.trim();
  return value.length > 0 && value.length <= 128 && !value.startsWith("-") && SAFE_MODEL.test(value);
}

export function effortChoices(caps: PromptCaps | null): string[] {
  if (!caps?.canSwitchEffort || !Array.isArray(caps.effortOptions)) return [];
  return caps.effortOptions.filter((item) => typeof item === "string" && item.length <= 32 && !item.startsWith("-") && SAFE_EFFORT.test(item));
}

export function modelChoices(caps: PromptCaps | null, seen: (string | undefined)[]): string[] {
  if (!caps?.channel || !MODEL_CHANNELS.has(caps.channel)) return [];
  const out: string[] = [];
  for (let index = seen.length - 1; index >= 0; index -= 1) {
    const model = seen[index]?.trim();
    if (model && isSafeModel(model) && !out.includes(model)) out.push(model);
  }
  if (caps.channel === "claude-cli") for (const alias of CLAUDE_ALIASES) if (!out.includes(alias)) out.push(alias);
  return out;
}

export function fitChoice(choice: PromptChoice, efforts: string[], models: string[]): PromptChoice {
  return {
    ...(choice.effort && efforts.includes(choice.effort) ? { effort: choice.effort } : {}),
    ...(choice.model && models.includes(choice.model) ? { model: choice.model } : {}),
  };
}

export function promptParams(ref: { provider: string; sessionId: string }, text: string, choice: PromptChoice): Record<string, string> {
  return { ...ref, text, ...(choice.effort ? { effort: choice.effort } : {}), ...(choice.model ? { model: choice.model } : {}) };
}

export function rememberedChoice(provider: string, sessionId: string): PromptChoice {
  return remembered.get(`${provider}\u0000${sessionId}`) ?? {};
}

export function rememberChoice(provider: string, sessionId: string, choice: PromptChoice): void {
  remembered.set(`${provider}\u0000${sessionId}`, choice);
}
