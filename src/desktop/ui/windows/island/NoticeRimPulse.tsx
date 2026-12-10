import { useEffect, useRef, useState, type CSSProperties } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useActiveAlert } from "./NotchAlert";
import {
  NOTICE_PULSE_MS,
  NOTICE_PULSE_STATIC_MS,
  noticePulseSignal,
  shouldTriggerNoticePulse,
} from "./noticePulse";
import "./NoticeRimPulse.css";

type PulseState = {
  id: number;
  active: boolean;
  color: string | null;
  staticOnly: boolean;
};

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
  const lastSignatureRef = useRef<string | null>(signature);
  const [pulse, setPulse] = useState<PulseState>({ id: 0, active: false, color: null, staticOnly: false });

  useEffect(() => {
    if (!enabled) {
      lastSignatureRef.current = null;
      setPulse((current) => (current.active ? { ...current, active: false } : current));
      return;
    }
    const nextSignal = signature ? { signature, color } : null;
    const prevSignature = lastSignatureRef.current;
    lastSignatureRef.current = signature;
    if (!shouldTriggerNoticePulse(prevSignature, nextSignal)) {
      if (!nextSignal) {
        setPulse((current) => (current.active ? { ...current, active: false } : current));
      }
      return;
    }
    const staticOnly = reducedMotion || isStageMotionDisabled();
    setPulse((current) => ({
      id: current.id + 1,
      active: true,
      color: nextSignal?.color ?? null,
      staticOnly,
    }));
    const timer = window.setTimeout(
      () => setPulse((current) => (current.active ? { ...current, active: false } : current)),
      staticOnly ? NOTICE_PULSE_STATIC_MS : NOTICE_PULSE_MS,
    );
    return () => window.clearTimeout(timer);
  }, [color, enabled, reducedMotion, signature]);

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
