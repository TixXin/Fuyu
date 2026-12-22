import { useSyncExternalStore } from "react";
import { isPanelOpen, subscribePanelAwake } from "../../components/island-widget/panelAwake";
import { refreshScheduler } from "../../lib/refresh-scheduler/scheduler";
import { readJson, writeJson } from "../../lib/storage";
import { getSystemStats, type BatteryStats, type SystemStats } from "./api";
import {
  appendBatterySample,
  BATTERY_HISTORY_KEY,
  normalizeBatteryHistory,
  type BatteryPoint,
} from "./batteryPrefs";

const TASK_ID = "system-stats";
const BAR_TASK_ID = "bar-battery";
const POLL_MS = 2000;
const BAR_POLL_MS = 60_000;
const BAR_SAVER_ACTIVE_MS = 120_000;
const BAR_SAVER_COLLAPSED_MS = 300_000;
const SAVER_ACTIVE_MS = 5000;
const HISTORY = 24;

export type StatsSnapshot = {
  stats: SystemStats | null;
  downs: readonly number[];
  batteryHistory: readonly BatteryPoint[];
};

let snapshot: StatsSnapshot = {
  stats: null,
  downs: [],
  batteryHistory: normalizeBatteryHistory(readJson(BATTERY_HISTORY_KEY)),
};
const listeners = new Set<() => void>();
const barListeners = new Set<() => void>();
let stop: (() => void) | null = null;

function poll() {
  read(true);
}

function read(everySample: boolean) {
  void getSystemStats()
    .then((stats) => {
      refreshScheduler.markRan(everySample ? TASK_ID : BAR_TASK_ID);
      const downs = everySample && stats.network ? [...snapshot.downs, stats.network.down].slice(-HISTORY) : snapshot.downs;
      let batteryHistory = snapshot.batteryHistory;
      if (stats.battery && typeof stats.battery.level === "number") {
        const next = appendBatterySample(batteryHistory, {
          at: Date.now(),
          level: stats.battery.level,
          pluggedIn: stats.battery.pluggedIn,
        });
        if (next !== batteryHistory) {
          batteryHistory = next;
          writeJson(BATTERY_HISTORY_KEY, batteryHistory);
        }
      }
      snapshot = { stats, downs, batteryHistory };
      for (const listener of [...listeners, ...barListeners]) listener();
    })
    .catch((failure: unknown) => console.error("Failed to read system stats", failure));
}

function startPolling(): () => void {
  let stopSchedule: (() => void) | null = null;
  const sync = () => {
    if (isPanelOpen() && !stopSchedule) {
      stopSchedule = refreshScheduler.register(
        {
          id: TASK_ID,
          normalMs: POLL_MS,
          collapsedNormalMs: POLL_MS,
          smartCollapsedMs: POLL_MS,
          saverActiveMs: SAVER_ACTIVE_MS,
          saverCollapsedMs: SAVER_ACTIVE_MS,
          refreshOnWake: true,
        },
        poll,
        { runImmediately: true },
      );
    } else if (!isPanelOpen() && stopSchedule) {
      stopSchedule();
      stopSchedule = null;
    }
  };
  if (!isPanelOpen() && snapshot.stats === null) {
    poll();
  }
  sync();
  const stopAwake = subscribePanelAwake(sync);
  return () => {
    stopAwake();
    stopSchedule?.();
    stopSchedule = null;
  };
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  stop ??= startPolling();
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) {
      stop?.();
      stop = null;
    }
  };
}

export function useSystemStats(): StatsSnapshot {
  return useSyncExternalStore(subscribe, () => snapshot);
}

let stopBar: (() => void) | null = null;

function startBar(): () => void {
  return refreshScheduler.register(
    {
      id: BAR_TASK_ID,
      normalMs: BAR_POLL_MS,
      smartCollapsedMs: BAR_POLL_MS,
      saverActiveMs: BAR_SAVER_ACTIVE_MS,
      saverCollapsedMs: BAR_SAVER_COLLAPSED_MS,
      refreshOnWake: true,
    },
    () => read(false),
    { runImmediately: true },
  );
}

function subscribeBar(listener: () => void) {
  barListeners.add(listener);
  stopBar ??= startBar();
  return () => {
    barListeners.delete(listener);
    if (barListeners.size > 0) return;
    stopBar?.();
    stopBar = null;
  };
}

export function useBarBattery(): BatteryStats | null {
  return useSyncExternalStore(subscribeBar, () => snapshot.stats?.battery ?? null);
}
