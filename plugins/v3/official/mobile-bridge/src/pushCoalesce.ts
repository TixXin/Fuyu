import type { Schedule } from "./pushQueue.ts";

export const SESSION_COALESCE_MS = 1500;
export const SESSION_COOLDOWN_MS = 15_000;
const MAX_TRACKED = 200;

interface PendingSlot<T> {
  value: T;
  cancel: () => unknown;
}

interface TrackEntry {
  collapseId: string;
  alertedAt: Map<string, number>;
}

export function createSessionCoalescer<T>(options: {
  schedule: Schedule;
  now: () => number;
  newId: () => string;
  coalesceMs?: number;
  cooldownMs?: number;
  onFlush: (key: string, value: T) => Promise<void>;
}) {
  const coalesceMs = options.coalesceMs ?? SESSION_COALESCE_MS;
  const cooldownMs = options.cooldownMs ?? SESSION_COOLDOWN_MS;
  const pending = new Map<string, PendingSlot<T>>();
  const tracks = new Map<string, TrackEntry>();

  function trackFor(key: string): TrackEntry {
    let entry = tracks.get(key);
    if (!entry) {
      entry = { collapseId: options.newId(), alertedAt: new Map() };
      tracks.set(key, entry);
      if (tracks.size > MAX_TRACKED) tracks.delete(tracks.keys().next().value as string);
    }
    return entry;
  }

  function cancel(key: string): boolean {
    const slot = pending.get(key);
    if (!slot) return false;
    pending.delete(key);
    void slot.cancel();
    return true;
  }

  async function queue(key: string, value: T): Promise<void> {
    if (coalesceMs <= 0) {
      cancel(key);
      await options.onFlush(key, value);
      return;
    }
    const existing = pending.get(key);
    if (existing) {
      existing.value = value;
      return;
    }
    const slot: PendingSlot<T> = { value, cancel: () => undefined };
    slot.cancel = options.schedule(() => {
      if (pending.get(key) !== slot) return;
      pending.delete(key);
      void options.onFlush(key, slot.value);
    }, coalesceMs);
    pending.set(key, slot);
  }

  function wakeFor(key: string, deviceId: string): { kind: "alert" | "update"; collapseId: string } {
    const entry = trackFor(key);
    const current = options.now();
    const last = entry.alertedAt.get(deviceId);
    if (last !== undefined && current - last < cooldownMs) {
      return { kind: "update", collapseId: entry.collapseId };
    }
    entry.alertedAt.set(deviceId, current);
    return { kind: "alert", collapseId: entry.collapseId };
  }

  function clear(): void {
    for (const key of [...pending.keys()]) cancel(key);
    tracks.clear();
  }

  return { queue, cancel, wakeFor, clear };
}
