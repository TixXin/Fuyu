import type { FuyuPushModule } from "../core/pushNative.ts";
import { buildPreviewSteps, type LiveLevel, type LivePreviewStep } from "./liveActivityModel.ts";

const PREVIEW_MS = 20_000;

type LivePreviewNative = Pick<FuyuPushModule, "startLiveActivity" | "updateLiveActivity" | "endLiveActivity" | "holdBackgroundTime" | "releaseBackgroundTime">;

export function createLivePreview(deps: {
  desktopId: string;
  now: () => number;
  schedule: (run: () => void, ms: number) => () => void;
  native: LivePreviewNative | null;
}) {
  let cancelTimers: Array<() => void> = [];
  let cancelCurrent: (() => void) | null = null;

  const stopPreview = (): void => {
    for (const cancel of cancelTimers) cancel();
    cancelTimers = [];
    cancelCurrent?.();
    cancelCurrent = null;
    deps.native?.releaseBackgroundTime?.();
    void deps.native?.endLiveActivity?.({ desktopId: deps.desktopId, dismissAfterSeconds: 0 }).catch(() => false);
  };

  const startPreview = (options: {
    computer: string;
    level: LiveLevel;
    demoTitle: string;
    onStep: (step: LivePreviewStep | null) => void;
    onDone: () => void;
  }): (() => void) => {
    stopPreview();
    deps.native?.holdBackgroundTime?.();
    const steps = buildPreviewSteps({
      desktopId: deps.desktopId,
      computer: options.computer,
      level: options.level,
      demoTitle: options.demoTitle,
      now: deps.now(),
    });
    let cancelled = false;
    cancelCurrent = () => {
      cancelled = true;
    };

    const runStep = async (step: LivePreviewStep) => {
      if (cancelled) return;
      options.onStep(step);
      if (step.stage === "start") {
        await deps.native?.startLiveActivity?.(step.payload).catch(() => null);
      } else if (step.stage === "done") {
        await deps.native?.endLiveActivity?.(step.payload).catch(() => false);
      } else {
        await deps.native?.updateLiveActivity?.(step.payload).catch(() => false);
      }
    };

    for (const step of steps) {
      if (step.delayMs === 0) void runStep(step);
      else cancelTimers.push(deps.schedule(() => void runStep(step), step.delayMs));
    }
    cancelTimers.push(
      deps.schedule(() => {
        if (cancelled) return;
        cancelTimers = [];
        cancelCurrent = null;
        deps.native?.releaseBackgroundTime?.();
        options.onStep(null);
        options.onDone();
      }, PREVIEW_MS),
    );

    return stopPreview;
  };

  return { startPreview, stopPreview };
}
