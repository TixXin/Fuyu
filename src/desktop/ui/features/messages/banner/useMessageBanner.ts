import { useCallback, useEffect, useState } from "react";
import { resolveBannerMotion, type BannerMotionPlan } from "../../../lib/theme/bannerMotion.ts";
import { bannerLifecycleReducer, initialBannerLifecycle, type BannerLifecycleState } from "./bannerLifecycle.ts";
import type { BannerMessage } from "./bannerMessages.ts";

const DEFAULT_BANNER_MOTION = resolveBannerMotion("unified", false);

export function useMessageBanner<T extends BannerMessage>(
  enabled: boolean,
  incoming: T | null,
  paused: boolean,
  motion: BannerMotionPlan = DEFAULT_BANNER_MOTION,
) {
  const [state, setState] = useState<BannerLifecycleState<T>>(initialBannerLifecycle);
  let current = state;
  if (enabled && incoming) {
    current = bannerLifecycleReducer(current, { type: "receive", message: incoming, motionMode: motion.mode });
  } else if (!enabled) {
    current = bannerLifecycleReducer(current, { type: "disable" });
  }
  if (motion.mode === "fade") {
    current = bannerLifecycleReducer(current, { type: "motionMode", motionMode: motion.mode });
  }
  if (current !== state) {
    setState(current);
  }

  const { banner, phase, shellPhase, instance } = current;
  const activeVersion = banner?.version ?? null;
  const durationMs = banner?.message.durationMs ?? 0;
  const isClosing = phase === "closing";

  useEffect(() => {
    if (activeVersion === null || paused || isClosing) return;
    const timer = window.setTimeout(() => setState((prev) => bannerLifecycleReducer(prev, { type: "close" })), durationMs);
    return () => window.clearTimeout(timer);
  }, [activeVersion, durationMs, paused, isClosing]);

  useEffect(() => {
    if (phase !== "entering") return;
    const timer = window.setTimeout(
      () => setState((prev) => bannerLifecycleReducer(prev, { type: "enterDone", instance })),
      motion.enterMs + motion.fallbackPadMs,
    );
    return () => window.clearTimeout(timer);
  }, [phase, instance, motion.enterMs, motion.fallbackPadMs]);

  useEffect(() => {
    if (phase !== "closing") return;
    const timers: number[] = [];
    if (motion.mode === "linked" && motion.retractBulgeMs > 0) {
      timers.push(window.setTimeout(
        () => setState((prev) => bannerLifecycleReducer(prev, { type: "shell", shellPhase: "retract" })),
        motion.retractBulgeDelayMs,
      ));
    }
    timers.push(window.setTimeout(
      () => setState((prev) => bannerLifecycleReducer(prev, { type: "closeDone", instance })),
      motion.exitMs + motion.fallbackPadMs,
    ));
    return () => {
      for (const timer of timers) window.clearTimeout(timer);
    };
  }, [phase, instance, motion.mode, motion.retractBulgeDelayMs, motion.retractBulgeMs, motion.exitMs, motion.fallbackPadMs]);

  useEffect(() => {
    if (shellPhase === "idle") return;
    const waitMs = shellPhase === "bulge"
      ? motion.bulgeMs
      : shellPhase === "retract"
        ? motion.retractBulgeMs
        : motion.settleMs;
    const nextPhase = shellPhase === "settle" ? "idle" : "settle";
    const timer = window.setTimeout(
      () => setState((prev) => bannerLifecycleReducer(prev, { type: "shell", shellPhase: nextPhase })),
      waitMs,
    );
    return () => window.clearTimeout(timer);
  }, [shellPhase, motion.bulgeMs, motion.retractBulgeMs, motion.settleMs]);

  const close = useCallback(() => {
    setState((prev) => bannerLifecycleReducer(prev, { type: "close" }));
  }, []);

  const finishEnter = useCallback(() => {
    setState((prev) => bannerLifecycleReducer(prev, { type: "enterDone", instance }));
  }, [instance]);

  const finishClose = useCallback(() => {
    setState((prev) => bannerLifecycleReducer(prev, { type: "closeDone", instance }));
  }, [instance]);

  return { banner, phase, shellPhase, instance, close, finishEnter, finishClose };
}
