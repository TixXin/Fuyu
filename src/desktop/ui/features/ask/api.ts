import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { NativeError } from "../../i18n/nativeError";

const VOICE_STATE_EVENT = "voice-input-state";

export type AskVoiceState =
  | { phase: "idle" }
  | { phase: "recording"; startedAtMs: number; limitSeconds: number; purpose?: "ask" }
  | { phase: "transcribing"; purpose?: "ask" }
  | { phase: "result"; text: string; purpose?: "ask" }
  | { phase: "failed"; error: NativeError; purpose?: "ask" };

export type VoiceModelStatus = { installed: boolean; supported: boolean };

export function toggleAskVoice() {
  return invoke<number | null>("voice_input_toggle", { purpose: "ask" });
}

export function cancelAskVoice(recording?: number) {
  return invoke<void>("voice_input_cancel", { purpose: "ask", recording });
}

export function getVoiceModelStatus() {
  return invoke<VoiceModelStatus>("voice_input_model_status");
}

export function listenAskVoice(handler: EventCallback<AskVoiceState>) {
  return listen<AskVoiceState>(VOICE_STATE_EVENT, handler);
}

export function openAnswerLink(url: string) {
  if (/^https?:\/\//i.test(url.trim())) void openUrl(url.trim()).catch((error: unknown) => console.error("Failed to open the link", error));
}
