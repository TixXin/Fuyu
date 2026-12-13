import {
  composeTranscript,
  mergeSpeechResult,
  normalizeVolume,
  type VoiceErrorKind,
  type VoiceLocale,
} from "./voiceText.ts";

export const HOLD_THRESHOLD_MS = 350;
export const SLIDE_CANCEL_PX = 56;
export const PROCESSING_TIMEOUT_MS = 1_800;

export {
  classifyVoiceError,
  composeTranscript,
  defaultVoiceLocale,
  insertTranscriptAtSelection,
  localeMatchesList,
  MAX_VOICE_DURATION_MS,
  mergeSpeechResult,
  normalizeVolume,
  pickRecognitionMode,
  toggleVoiceLocale,
  type TextSelection,
  type VoiceErrorKind,
  type VoiceLocale,
} from "./voiceText.ts";

export type VoicePhase = "idle" | "requesting" | "listening" | "processing" | "error" | "cancelled";
export type VoiceInputMode = "hold" | "tap";

export type VoiceLabelKind =
  | "idle"
  | "requesting"
  | "listeningHold"
  | "listeningCancel"
  | "listeningTap"
  | "processing";

export type VoiceState = {
  phase: VoicePhase;
  mode: VoiceInputMode | null;
  runId: number;
  pressedAt: number | null;
  releasedWhileRequesting: boolean;
  cancelArmed: boolean;
  interimText: string;
  finalSegments: string[];
  lastFinalChunk: string;
  volume: number;
  error: VoiceErrorKind | null;
  preservedText: string;
  committedText: string | null;
  locale: VoiceLocale;
};

export type VoiceEffect =
  | { type: "requestAccess"; runId: number; locale: VoiceLocale }
  | { type: "startRecognition"; runId: number; locale: VoiceLocale; onDevice: boolean }
  | { type: "stopRecognition"; runId: number }
  | { type: "abortRecognition"; runId: number }
  | { type: "commitText"; text: string }
  | { type: "haptic"; kind: "start" | "stop" | "cancel" | "error" }
  | { type: "announce"; kind: "started" | "stopped" | "cancelled" | "error"; error?: VoiceErrorKind };

export type VoiceEvent =
  | { type: "PRESS_IN"; now: number; screenReader?: boolean }
  | { type: "PRESS_OUT"; now: number }
  | { type: "SLIDE_MOVE"; dy: number }
  | { type: "TAP_TOGGLE"; now: number }
  | { type: "ACCESS_GRANTED"; runId: number; onDevice: boolean }
  | { type: "ACCESS_DECLINED"; runId: number }
  | { type: "ACCESS_FAILED"; runId: number; error: VoiceErrorKind }
  | { type: "RESULT"; runId: number; transcript: string; isFinal: boolean }
  | { type: "VOLUME"; runId: number; value: number }
  | { type: "END"; runId: number }
  | { type: "PROCESSING_TIMEOUT"; runId: number }
  | { type: "DURATION_LIMIT"; runId: number }
  | { type: "INTERRUPT"; runId?: number }
  | { type: "ERROR"; runId: number; error: VoiceErrorKind }
  | { type: "CANCEL" }
  | { type: "LEAVE" }
  | { type: "DISMISS" }
  | { type: "SET_LOCALE"; locale: VoiceLocale };

export type VoiceTransition = { state: VoiceState; effects: VoiceEffect[] };

export function createVoiceState(locale: VoiceLocale): VoiceState {
  return {
    phase: "idle",
    mode: null,
    runId: 0,
    pressedAt: null,
    releasedWhileRequesting: false,
    cancelArmed: false,
    interimText: "",
    finalSegments: [],
    lastFinalChunk: "",
    volume: 0,
    error: null,
    preservedText: "",
    committedText: null,
    locale,
  };
}

export function voiceButtonLabelKind(state: VoiceState): VoiceLabelKind {
  if (state.phase === "requesting") return "requesting";
  if (state.phase === "processing") return "processing";
  if (state.phase === "listening") {
    if (state.cancelArmed) return "listeningCancel";
    return state.mode === "tap" ? "listeningTap" : "listeningHold";
  }
  return "idle";
}

function resetRunFields(state: VoiceState, patch: Partial<VoiceState>): VoiceState {
  return {
    ...state,
    mode: null,
    pressedAt: null,
    releasedWhileRequesting: false,
    cancelArmed: false,
    interimText: "",
    finalSegments: [],
    lastFinalChunk: "",
    volume: 0,
    error: null,
    preservedText: "",
    committedText: null,
    ...patch,
  };
}

function beginRun(state: VoiceState, mode: VoiceInputMode, now: number): VoiceTransition {
  const runId = state.runId + 1;
  return {
    state: resetRunFields(state, { phase: "requesting", mode, runId, pressedAt: now }),
    effects: [{ type: "requestAccess", runId, locale: state.locale }],
  };
}

function finishActive(state: VoiceState): VoiceTransition {
  const text = composeTranscript(state.finalSegments, state.interimText);
  if (text) {
    return {
      state: resetRunFields(state, { phase: "idle", committedText: text }),
      effects: [
        { type: "commitText", text },
        { type: "announce", kind: "stopped" },
      ],
    };
  }
  return {
    state: resetRunFields(state, { phase: "error", error: "no-speech" }),
    effects: [
      { type: "haptic", kind: "error" },
      { type: "announce", kind: "error", error: "no-speech" },
    ],
  };
}

function preserveAndFail(state: VoiceState, error: VoiceErrorKind, abortNative: boolean): VoiceTransition {
  const text = composeTranscript(state.finalSegments, state.interimText);
  const effects: VoiceEffect[] = [];
  if (abortNative) effects.push({ type: "abortRecognition", runId: state.runId });
  if (text) effects.push({ type: "commitText", text });
  effects.push({ type: "haptic", kind: "error" }, { type: "announce", kind: "error", error });
  return {
    state: resetRunFields(state, {
      phase: "error",
      error,
      preservedText: text,
      committedText: text || null,
    }),
    effects,
  };
}

export function reduceVoice(state: VoiceState, event: VoiceEvent): VoiceTransition {
  switch (event.type) {
    case "PRESS_IN": {
      if (state.phase === "idle" || state.phase === "error" || state.phase === "cancelled") {
        return beginRun(state, event.screenReader ? "tap" : "hold", event.now);
      }
      if (state.phase === "listening" && state.mode === "tap") {
        return {
          state: { ...state, phase: "processing", cancelArmed: false, volume: 0 },
          effects: [
            { type: "stopRecognition", runId: state.runId },
            { type: "haptic", kind: "stop" },
          ],
        };
      }
      return { state, effects: [] };
    }

    case "TAP_TOGGLE": {
      if (state.phase === "idle" || state.phase === "error" || state.phase === "cancelled") {
        return beginRun(state, "tap", event.now);
      }
      if (state.phase === "listening") {
        return {
          state: { ...state, phase: "processing", cancelArmed: false, volume: 0 },
          effects: [
            { type: "stopRecognition", runId: state.runId },
            { type: "haptic", kind: "stop" },
          ],
        };
      }
      return { state, effects: [] };
    }

    case "PRESS_OUT": {
      if (state.phase === "requesting") return { state: { ...state, releasedWhileRequesting: true }, effects: [] };
      if (state.phase !== "listening" || state.mode !== "hold") return { state, effects: [] };
      if (state.cancelArmed) {
        return {
          state: resetRunFields(state, { phase: "cancelled", runId: state.runId + 1 }),
          effects: [
            { type: "abortRecognition", runId: state.runId },
            { type: "haptic", kind: "cancel" },
            { type: "announce", kind: "cancelled" },
          ],
        };
      }
      if (state.pressedAt !== null && event.now - state.pressedAt < HOLD_THRESHOLD_MS) {
        return { state: { ...state, mode: "tap", cancelArmed: false }, effects: [] };
      }
      return {
        state: { ...state, phase: "processing", cancelArmed: false, volume: 0 },
        effects: [
          { type: "stopRecognition", runId: state.runId },
          { type: "haptic", kind: "stop" },
        ],
      };
    }

    case "SLIDE_MOVE": {
      if (state.phase !== "listening" || state.mode !== "hold") return { state, effects: [] };
      const armed = event.dy <= -SLIDE_CANCEL_PX;
      if (armed === state.cancelArmed) return { state, effects: [] };
      return { state: { ...state, cancelArmed: armed }, effects: armed ? [{ type: "haptic", kind: "cancel" }] : [] };
    }

    case "ACCESS_GRANTED": {
      if (state.phase !== "requesting" || event.runId !== state.runId) return { state, effects: [] };
      const mode: VoiceInputMode = state.releasedWhileRequesting ? "tap" : (state.mode ?? "hold");
      return {
        state: { ...state, phase: "listening", mode, releasedWhileRequesting: false },
        effects: [
          { type: "startRecognition", runId: state.runId, locale: state.locale, onDevice: event.onDevice },
          { type: "haptic", kind: "start" },
          { type: "announce", kind: "started" },
        ],
      };
    }

    case "ACCESS_DECLINED":
      if (state.phase !== "requesting" || event.runId !== state.runId) return { state, effects: [] };
      return { state: resetRunFields(state, { phase: "idle" }), effects: [] };

    case "ACCESS_FAILED":
      if (state.phase !== "requesting" || event.runId !== state.runId) return { state, effects: [] };
      return {
        state: resetRunFields(state, { phase: "error", error: event.error }),
        effects: [
          { type: "haptic", kind: "error" },
          { type: "announce", kind: "error", error: event.error },
        ],
      };

    case "RESULT": {
      if ((state.phase !== "listening" && state.phase !== "processing") || event.runId !== state.runId) {
        return { state, effects: [] };
      }
      const merged = mergeSpeechResult(state.finalSegments, state.lastFinalChunk, event.transcript, event.isFinal);
      return {
        state: { ...state, finalSegments: merged.finalSegments, lastFinalChunk: merged.lastFinalChunk, interimText: merged.interimText },
        effects: [],
      };
    }

    case "VOLUME":
      if (state.phase !== "listening" || event.runId !== state.runId) return { state, effects: [] };
      return { state: { ...state, volume: normalizeVolume(event.value) }, effects: [] };

    case "END":
      if ((state.phase !== "listening" && state.phase !== "processing") || event.runId !== state.runId) return { state, effects: [] };
      return finishActive(state);

    case "PROCESSING_TIMEOUT":
      if (state.phase !== "processing" || event.runId !== state.runId) return { state, effects: [] };
      return finishActive(state);

    case "DURATION_LIMIT":
      if (state.phase !== "listening" || event.runId !== state.runId) return { state, effects: [] };
      return preserveAndFail(state, "limit", true);

    case "INTERRUPT":
      if (event.runId !== undefined && event.runId !== state.runId) return { state, effects: [] };
      if (state.phase === "requesting") return { state: resetRunFields(state, { phase: "idle", runId: state.runId + 1 }), effects: [] };
      if (state.phase !== "listening" && state.phase !== "processing") return { state, effects: [] };
      return preserveAndFail(state, "interrupted", true);

    case "ERROR":
      if ((state.phase !== "listening" && state.phase !== "processing") || event.runId !== state.runId) return { state, effects: [] };
      return preserveAndFail(state, event.error, false);

    case "CANCEL": {
      if (state.phase === "idle" || state.phase === "cancelled") return { state, effects: [] };
      const shouldAbort = state.phase === "listening" || state.phase === "processing";
      return {
        state: resetRunFields(state, { phase: "cancelled", runId: state.runId + 1 }),
        effects: [
          ...(shouldAbort ? [{ type: "abortRecognition" as const, runId: state.runId }] : []),
          { type: "haptic", kind: "cancel" },
          { type: "announce", kind: "cancelled" },
        ],
      };
    }

    case "LEAVE": {
      if (state.phase === "idle") return { state, effects: [] };
      const shouldAbort = state.phase === "listening" || state.phase === "processing";
      return {
        state: resetRunFields(state, { phase: "idle", runId: state.runId + 1 }),
        effects: shouldAbort ? [{ type: "abortRecognition", runId: state.runId }] : [],
      };
    }

    case "DISMISS":
      if (state.phase === "error" || state.phase === "cancelled") return { state: resetRunFields(state, { phase: "idle" }), effects: [] };
      return { state, effects: [] };

    case "SET_LOCALE":
      if (event.locale === state.locale) return { state, effects: [] };
      return { state: { ...state, locale: event.locale }, effects: [] };
  }
}
