import { useEffect, useState, type CSSProperties } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useActiveAlert } from "./NotchAlert";
import {
  INITIAL_NOTICE_PULSE_STATE,
  NOTICE_PULSE_MS,
  NOTICE_PULSE_STATIC_MS,
  expireNoticePulse,
  noticePulseSignal,
  reconcileNoticePulse,
  type NoticePulseState,
} from "./noticePulse";
import "./NoticeRimPulse.css";

function isStageMotionDisabled(): boolean {
  const island = document.querySelector<HTMLElement>(".island");
  if (!island) return false;
  return window.getComputedStyle(island).getPropertyValue("--island-opacity-duration").trim() === "0ms";
}

export function NoticeRimPulse({ enabled }: { enabled: boolean }) {
  const contributed = useIslandContributed();
  const activeAlert = useActiveAlert();
  const reducedMotion = useReducedMotion();
  const signal = enabled
    ? noticePulseSignal({
        previewKey: contributed.preview?.key ?? null,
        alertId: activeAlert?.id ?? null,
        glow: contributed.glow,
      })
    : null;
  const signature = signal?.signature ?? null;
  const color = signal?.color ?? null;
  const [pulse, setPulse] = useState<NoticePulseState>(() => ({
    ...INITIAL_NOTICE_PULSE_STATE,
    lastSignature: signature,
  }));

  useEffect(() => {
    const nextSignal = signature ? { signature, color } : null;
    setPulse((current) =>
      reconcileNoticePulse(current, {
        enabled,
        signal: nextSignal,
        staticOnly: reducedMotion || isStageMotionDisabled(),
      }),
    );
  }, [color, enabled, reducedMotion, signature]);

  useEffect(() => {
    if (!pulse.active) return;
    const pulseId = pulse.id;
    const timer = window.setTimeout(
      () => setPulse((current) => expireNoticePulse(current, pulseId)),
      pulse.staticOnly ? NOTICE_PULSE_STATIC_MS : NOTICE_PULSE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [pulse.active, pulse.id, pulse.staticOnly]);

  if (!enabled || !pulse.active) return null;

  return (
    <div
      key={pulse.id}
      className={`island-notice-pulse${pulse.staticOnly ? " island-notice-pulse--static" : ""}`}
      style={pulse.color ? ({ "--notice-pulse-color": pulse.color } as CSSProperties) : undefined}
      aria-hidden="true"
    >
      <span className="island-notice-pulse__edge" />
      <span className="island-notice-pulse__wave" />
    </div>
  );
}
