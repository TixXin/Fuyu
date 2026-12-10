import {
  getStartupTraceEnabled,
  notifyIslandFirstFrame,
  recordFrontendStartupTrace,
  setStartupTraceEnabled,
} from "./startup-trace/api.ts";

export { getStartupTraceEnabled, notifyIslandFirstFrame, setStartupTraceEnabled };

export type FrontendStartupSpan = {
  name: string;
  startEpochMs: number;
  durationMs: number;
  detail?: string;
};

export type FrontendStartupMilestone = {
  name: string;
  epochMs: number;
  detail?: string;
};

export type StartupTraceBuffer = {
  window: string;
  spans: FrontendStartupSpan[];
  milestones: FrontendStartupMilestone[];
};

const SETTINGS_STORAGE_KEY = "fuyu-settings";

export function shouldDeferSettingsFileSync(
  windowKind: string | null,
  hasLocalSettings: boolean,
): boolean {
  return windowKind === null && hasLocalSettings;
}

export function hasLocalSettingsSnapshot(): boolean {
  try {
    return typeof localStorage !== "undefined" && localStorage.getItem(SETTINGS_STORAGE_KEY) !== null;
  } catch {
    return false;
  }
}

export function createStartupTraceBuffer(windowKind: string | null): StartupTraceBuffer {
  return {
    window: windowKind ?? "main",
    spans: [],
    milestones: [],
  };
}

export function recordMilestone(
  buffer: StartupTraceBuffer,
  name: string,
  epochMs = Date.now(),
  detail?: string,
): void {
  buffer.milestones.push(detail ? { name, epochMs, detail } : { name, epochMs });
}

export function measureAsyncStage<T>(
  buffer: StartupTraceBuffer,
  name: string,
  run: () => Promise<T>,
): Promise<T> {
  const startEpochMs = Date.now();
  const startPerf = performance.now();
  return run().then(
    (value) => {
      buffer.spans.push({
        name,
        startEpochMs,
        durationMs: Math.max(0, performance.now() - startPerf),
      });
      return value;
    },
    (error: unknown) => {
      buffer.spans.push({
        name,
        startEpochMs,
        durationMs: Math.max(0, performance.now() - startPerf),
        detail: "error",
      });
      throw error;
    },
  );
}

export async function flushStartupTraceIfEnabled(buffer: StartupTraceBuffer): Promise<boolean> {
  const enabled = await getStartupTraceEnabled().catch(() => false);
  if (!enabled) return false;
  await recordFrontendStartupTrace(buffer).catch(() => undefined);
  return true;
}

const activeBuffer = createStartupTraceBuffer(
  typeof window !== "undefined" ? new URLSearchParams(window.location.search).get("window") : null,
);

export function startupBuffer(): StartupTraceBuffer {
  return activeBuffer;
}
