import { MOTION_SLOW_MS } from "../../lib/theme/motionTokens.ts";

export const NOTICE_PULSE_CYCLES = 2;
export const NOTICE_PULSE_MS = MOTION_SLOW_MS * NOTICE_PULSE_CYCLES;
export const NOTICE_PULSE_STATIC_MS = MOTION_SLOW_MS;

export type NoticeGlowInput = {
  color: string;
  reason: string;
  pulse?: boolean;
} | null;

export type NoticePulseSignal = {
  signature: string;
  color: string | null;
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

export function shouldTriggerNoticePulse(
  previousSignature: string | null,
  next: NoticePulseSignal | null,
): boolean {
  return next !== null && next.signature !== previousSignature;
}
