import { MOTION_SLOW_MS } from "../../lib/theme/motionTokens.ts";

export const NOTICE_PULSE_CYCLES = 2;
export const NOTICE_PULSE_MS = MOTION_SLOW_MS * NOTICE_PULSE_CYCLES;
export const NOTICE_PULSE_STATIC_MS = MOTION_SLOW_MS;
export const NOTICE_PULSE_MEMORY = 16;

export type NoticeGlowInput = {
  color: string;
  reason: string;
  pulse?: boolean;
} | null;

export type NoticePulseSignal = {
  signature: string;
  color: string | null;
};

export type NoticePulseState = {
  id: number;
  active: boolean;
  color: string | null;
  staticOnly: boolean;
  lastSignature: string | null;
  pulsed: readonly string[];
};

export const INITIAL_NOTICE_PULSE_STATE: NoticePulseState = {
  id: 0,
  active: false,
  color: null,
  staticOnly: false,
  lastSignature: null,
  pulsed: [],
};

export function noticePulseSignal({
  previewKey,
  alertId,
  glow,
}: {
  previewKey: string | null;
  alertId: string | null;
  glow: NoticeGlowInput;
}): NoticePulseSignal | null {
  if (previewKey) {
    return { signature: `preview:${previewKey}`, color: glow?.color ?? null };
  }
  if (alertId) {
    return { signature: `alert:${alertId}`, color: glow?.color ?? null };
  }
  if (glow && glow.reason.startsWith("messages.")) {
    return { signature: `glow:${glow.reason}:${glow.color}`, color: glow.color };
  }
  return null;
}

export function initialNoticePulse(signature: string | null): NoticePulseState {
  return { ...INITIAL_NOTICE_PULSE_STATE, lastSignature: signature, pulsed: signature?.startsWith("preview:") ? [signature] : [] };
}

export function shouldTriggerNoticePulse(
  previousSignature: string | null,
  next: NoticePulseSignal | null,
): boolean {
  return next !== null && next.signature !== previousSignature;
}

export function reconcileNoticePulse(
  current: NoticePulseState,
  {
    enabled,
    signal,
    staticOnly,
  }: {
    enabled: boolean;
    signal: NoticePulseSignal | null;
    staticOnly: boolean;
  },
): NoticePulseState {
  if (!enabled) {
    return current.active ? { ...current, active: false } : current;
  }
  const nextSignature = signal?.signature ?? null;
  const repeat = nextSignature !== null && nextSignature.startsWith("preview:") && current.pulsed.includes(nextSignature);
  if (repeat || !shouldTriggerNoticePulse(current.lastSignature, signal)) {
    if (!signal) {
      if (!current.active && current.lastSignature === null) return current;
      return { ...current, active: false, lastSignature: null };
    }
    if (current.lastSignature === nextSignature && current.color === signal.color) {
      return current;
    }
    return { ...current, color: signal.color, lastSignature: nextSignature };
  }
  return {
    id: current.id + 1,
    active: true,
    color: signal?.color ?? null,
    staticOnly,
    lastSignature: nextSignature,
    pulsed: nextSignature?.startsWith("preview:") ? [...current.pulsed, nextSignature].slice(-NOTICE_PULSE_MEMORY) : current.pulsed,
  };
}

export function expireNoticePulse(current: NoticePulseState, pulseId: number): NoticePulseState {
  if (!current.active || current.id !== pulseId) return current;
  return { ...current, active: false };
}
