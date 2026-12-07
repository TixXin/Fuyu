import type { PowerMode } from "../settings/types";
import {
  resolveEffectivePowerMode,
  resolveTaskInterval,
  shouldRefreshOnWake,
  type RefreshPolicyState,
  type RefreshScheduleSpec,
} from "./policy.ts";

export type PowerModeSnapshot = {
  userMode: PowerMode;
  systemLowPower: boolean;
  effectiveMode: PowerMode;
  active: boolean;
};

export type SchedulerClock = {
  now: () => number;
  setInterval: (callback: () => void, ms: number) => unknown;
  clearInterval: (handle: unknown) => void;
};

export type ScheduledTaskSummary = {
  id: string;
  intervalMs: number | null;
  lastRunAt: number;
};

type TaskRecord = {
  spec: RefreshScheduleSpec;
  callback: () => void;
  intervalMs: number | null;
  handle: unknown;
  lastRunAt: number;
};

const DEFAULT_CLOCK: SchedulerClock = {
  now: () => Date.now(),
  setInterval: (callback, ms) => globalThis.setInterval(callback, ms),
  clearInterval: (handle) => globalThis.clearInterval(handle as ReturnType<typeof globalThis.setInterval>),
};

export function createRefreshScheduler(clock: SchedulerClock = DEFAULT_CLOCK) {
  let state: RefreshPolicyState = {
    userMode: "smart",
    systemLowPower: false,
    active: false,
    hidden: typeof document !== "undefined" ? document.hidden : false,
  };
  let snapshot: PowerModeSnapshot = {
    userMode: state.userMode,
    systemLowPower: state.systemLowPower,
    effectiveMode: resolveEffectivePowerMode(state.userMode, state.systemLowPower),
    active: state.active,
  };
  const tasks = new Set<TaskRecord>();
  const listeners = new Set<() => void>();

  function emitSnapshot() {
    const effectiveMode = resolveEffectivePowerMode(state.userMode, state.systemLowPower);
    if (
      snapshot.userMode === state.userMode &&
      snapshot.systemLowPower === state.systemLowPower &&
      snapshot.effectiveMode === effectiveMode &&
      snapshot.active === state.active
    ) {
      return;
    }
    snapshot = {
      userMode: state.userMode,
      systemLowPower: state.systemLowPower,
      effectiveMode,
      active: state.active,
    };
    for (const listener of listeners) listener();
  }

  function runTask(record: TaskRecord) {
    record.lastRunAt = clock.now();
    record.callback();
  }

  function stopHandle(record: TaskRecord) {
    if (record.handle !== null) {
      clock.clearInterval(record.handle);
      record.handle = null;
    }
  }

  function syncTask(record: TaskRecord, allowWakeRun: boolean) {
    const prev = record.intervalMs;
    const next = resolveTaskInterval(record.spec, state);
    if (prev === next) return;
    stopHandle(record);
    record.intervalMs = next;
    if (next !== null) {
      if (allowWakeRun && shouldRefreshOnWake(record.spec, prev, next, record.lastRunAt, clock.now())) {
        runTask(record);
      }
      if (tasks.has(record) && record.intervalMs === next) {
        record.handle = clock.setInterval(() => runTask(record), next);
      }
    }
  }

  function syncAll() {
    for (const record of [...tasks]) {
      if (tasks.has(record)) syncTask(record, true);
    }
  }

  function updateState(patch: Partial<RefreshPolicyState>) {
    const next: RefreshPolicyState = { ...state, ...patch };
    if (
      next.userMode === state.userMode &&
      next.systemLowPower === state.systemLowPower &&
      next.active === state.active &&
      next.hidden === state.hidden
    ) {
      return;
    }
    state = next;
    emitSnapshot();
    syncAll();
  }

  function register(
    spec: RefreshScheduleSpec,
    callback: () => void,
    options?: { runImmediately?: boolean },
  ): () => void {
    const record: TaskRecord = {
      spec,
      callback,
      intervalMs: null,
      handle: null,
      lastRunAt: 0,
    };
    tasks.add(record);
    if (options?.runImmediately) {
      runTask(record);
    }
    if (tasks.has(record)) {
      syncTask(record, false);
    }
    return () => {
      tasks.delete(record);
      stopHandle(record);
    };
  }

  function markRan(id: string) {
    const at = clock.now();
    for (const record of tasks) {
      if (record.spec.id === id) record.lastRunAt = at;
    }
  }

  function listTasks(): ScheduledTaskSummary[] {
    return [...tasks].map((record) => ({
      id: record.spec.id,
      intervalMs: record.intervalMs,
      lastRunAt: record.lastRunAt,
    }));
  }

  return {
    register,
    markRan,
    setUserPowerMode: (userMode: PowerMode) => updateState({ userMode }),
    setSystemLowPower: (systemLowPower: boolean) => updateState({ systemLowPower }),
    setIslandActivity: (active: boolean) => updateState({ active }),
    setDocumentHidden: (hidden: boolean) => updateState({ hidden }),
    getPowerSnapshot: () => snapshot,
    subscribePowerSnapshot: (listener: () => void) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    listTasks,
  };
}

export const refreshScheduler = createRefreshScheduler();

if (typeof document !== "undefined" && typeof document.addEventListener === "function") {
  document.addEventListener("visibilitychange", () => {
    refreshScheduler.setDocumentHidden(document.hidden);
  });
}
