export type ResolvedAutoDirection = "zh-en" | "en-zh";

export type ScriptCounts = {
  han: number;
  otherLetters: number;
  otherWords: number;
};

export type AutoTranslationRun = {
  text: string;
  sep: string;
  direction: ResolvedAutoDirection;
};

export type AutoTranslationPlan =
  | { mode: "single"; direction: ResolvedAutoDirection }
  | { mode: "split"; runs: AutoTranslationRun[] };

export function countScript(text: string): ScriptCounts;
export function resolveAutoSegmentDirection(text: string): ResolvedAutoDirection;
export function planAutoTranslation(text: string): AutoTranslationPlan;
export function translateWithAutoDirection(
  text: string,
  direction: string,
  run: (text: string, direction: string) => Promise<string>,
): Promise<string>;
export function translateWithEngineDirection(
  text: string,
  direction: string,
  run: (text: string, direction: string) => Promise<string>,
): Promise<string>;
export function translateBlocksWithAutoDirection(
  texts: readonly string[],
  direction: string,
  ask: (text: string, direction: string) => Promise<string>,
  options?: { parallel?: number; wanted?: () => boolean },
): Promise<{ texts: (string | null)[]; error: unknown }>;
