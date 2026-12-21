import { AppState, Platform } from "react-native";
import { connection } from "../core/connection.ts";
import { fuyuPush, type LiveSupportInfo } from "../core/pushNative.ts";
import {
  createLiveActivityController,
  PREVIEW_DESKTOP_ID,
  readLiveSupportFrom,
} from "./liveActivityController.ts";
import { buildPreviewSteps, type LiveLevel, type LivePreviewStep } from "./liveActivityModel.ts";
import { prefsStore } from "./prefs.ts";

export { PREVIEW_DESKTOP_ID };

export function readLiveSupport(): LiveSupportInfo {
  return readLiveSupportFrom(fuyuPush);
}

const platform = Platform.OS === "ios" ? "ios" : Platform.OS === "android" ? "android" : "web";

const core = createLiveActivityController({
  platform,
  now: () => Date.now(),
  schedule: (run, ms) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
  },
  appActive: () => (AppState.currentState ?? "active") === "active",
  subscribeApp: (listener) => {
    const sub = AppState.addEventListener("change", listener);
    return () => sub.remove();
  },
  isDev: typeof __DEV__ === "boolean" ? __DEV__ : false,
  connection,
  prefs: prefsStore,
  native: fuyuPush,
});

let previewTimers: Array<ReturnType<typeof setTimeout>> = [];
let previewStopCb: (() => void) | null = null;

function stopPreview(): void {
  for (const timer of previewTimers) clearTimeout(timer);
  previewTimers = [];
  previewStopCb?.();
  previewStopCb = null;
  void fuyuPush?.endLiveActivity?.({ desktopId: PREVIEW_DESKTOP_ID, dismissAfterSeconds: 0 }).catch(() => false);
}

function startPreview(options: {
  computer: string;
  level: LiveLevel;
  demoTitle: string;
  onStep: (step: LivePreviewStep | null) => void;
  onDone: () => void;
}): () => void {
  stopPreview();
  const steps = buildPreviewSteps({
    desktopId: PREVIEW_DESKTOP_ID,
    computer: options.computer,
    level: options.level,
    demoTitle: options.demoTitle,
    now: Date.now(),
  });
  let cancelled = false;
  previewStopCb = () => {
    cancelled = true;
  };

  const runStep = async (step: LivePreviewStep) => {
    if (cancelled) return;
    options.onStep(step);
    if (step.stage === "start") {
      await fuyuPush?.startLiveActivity?.(step.payload).catch(() => null);
    } else if (step.stage === "done") {
      await fuyuPush?.endLiveActivity?.(step.payload).catch(() => false);
    } else {
      await fuyuPush?.updateLiveActivity?.(step.payload).catch(() => false);
    }
  };

  for (const step of steps) {
    if (step.delayMs === 0) void runStep(step);
    else previewTimers.push(setTimeout(() => void runStep(step), step.delayMs));
  }
  previewTimers.push(
    setTimeout(() => {
      if (cancelled) return;
      previewTimers = [];
      previewStopCb = null;
      options.onStep(null);
      options.onDone();
    }, 20_000),
  );

  return () => stopPreview();
}

export const liveActivityManager = {
  ...core,
  startPreview,
  stopPreview,
};
