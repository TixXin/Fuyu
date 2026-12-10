import type { AskVoiceState } from "./api.ts";

export type AskVoiceView = { kind: "recording" } | { kind: "transcribing" } | { kind: "empty" } | { kind: "error"; error: unknown } | null;

export function voiceViewOf(state: AskVoiceState): AskVoiceView | "text" | "ignore" {
  if (state.phase === "idle") return null;
  if (state.purpose !== "ask") return "ignore";
  if (state.phase === "recording") return { kind: "recording" };
  if (state.phase === "transcribing") return { kind: "transcribing" };
  if (state.phase === "failed") return { kind: "error", error: state.error };
  return state.text.trim() ? "text" : { kind: "empty" };
}
