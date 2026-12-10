import { useSyncExternalStore } from "react";
import { refreshScheduler } from "../../lib/refresh-scheduler/scheduler";
import { getPeripheralBatteries, listenPeripheralBatteries, type PeripheralBattery } from "./api";

const TASK_ID = "peripheral-battery";
const POLL_MS = 60_000;
const SMART_COLLAPSED_MS = 180_000;
const SAVER_ACTIVE_MS = 120_000;
const SAVER_COLLAPSED_MS = 300_000;

export type PeripheralBatteries = { list: readonly PeripheralBattery[]; loaded: boolean; revision: number };

let snapshot: PeripheralBatteries = { list: [], loaded: false, revision: 0 };
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;

function set(list: readonly PeripheralBattery[]) {
  snapshot = { list, loaded: true, revision: snapshot.revision + 1 };
  refreshScheduler.markRan(TASK_ID);
  for (const listener of listeners) listener();
}

export function getPeripheralBatteryRevision() {
  return snapshot.revision;
}

export function refreshPeripheralBatteries() {
  read();
}

function read() {
  void getPeripheralBatteries()
    .then(set)
    .catch((failure: unknown) => console.error("Failed to read peripheral batteries", failure));
}

function start() {
  let alive = true;
  let unlisten: (() => void) | null = null;
  void listenPeripheralBatteries(set)
    .then((stopListening) => {
      if (alive) unlisten = stopListening;
      else stopListening();
    })
    .catch((failure: unknown) => console.error("Failed to listen for peripheral batteries", failure));
  const stopPolling = refreshScheduler.register(
    {
      id: TASK_ID,
      normalMs: POLL_MS,
      smartCollapsedMs: SMART_COLLAPSED_MS,
      saverActiveMs: SAVER_ACTIVE_MS,
      saverCollapsedMs: SAVER_COLLAPSED_MS,
      refreshOnWake: true,
    },
    read,
    { runImmediately: true },
  );
  return () => {
    alive = false;
    unlisten?.();
    stopPolling();
  };
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  stop ??= start();
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) {
      stop?.();
      stop = null;
      snapshot = { list: [], loaded: false, revision: snapshot.revision };
    }
  };
}

export function usePeripheralBatteries(): PeripheralBatteries {
  return useSyncExternalStore(subscribe, () => snapshot);
}
