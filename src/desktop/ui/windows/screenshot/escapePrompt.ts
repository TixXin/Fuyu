export const ESCAPE_PROMPT_MS = 3000;
const SAME_PRESS_MS = 100;

export type EscapeStep = "quit" | "ask" | "ignore";

export function escapeStep(unsaved: boolean, repeat: boolean, askedAt: number | null, pressedAt: number): EscapeStep {
  if (!unsaved) return "quit";
  if (repeat) return "ignore";
  if (askedAt === null || pressedAt - askedAt > ESCAPE_PROMPT_MS) return "ask";
  return pressedAt - askedAt < SAME_PRESS_MS ? "ignore" : "quit";
}
