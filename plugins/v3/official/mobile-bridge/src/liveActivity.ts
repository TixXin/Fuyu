import type {
  LiveActivityState,
  LivePushPayload,
  LiveWakeMeta,
  PairedDevice,
  PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { createLiveOrder, type LiveOrder } from "./liveOrder.ts";
import type { Schedule } from "./pushQueue.ts";
import {
  buildLivePayload,
  isLiveEnabledFor,
  liveLevelFor,
  normalizeCategory,
  selectLiveSnapshot,
  type LiveApprovalInput,
  type LiveSessionInput,
  type LiveSnapshot,
} from "./liveActivitySelect.ts";

export { buildLivePayload, isLiveEnabledFor, liveLevelFor, normalizeCategory, selectLiveSnapshot };
export type { LiveApprovalInput, LiveSessionInput, LiveSnapshot };

export const LIVE_REMOTE_MIN_INTERVAL_MS = 5 * 60_000;
export const LIVE_COALESCE_MS = LIVE_REMOTE_MIN_INTERVAL_MS;
export const LIVE_HIGH_PRIORITY_HOURLY_CAP = 6;
export const LIVE_STALE_SECONDS = 30 * 60;
export const LIVE_DISMISSAL_SECONDS = 10 * 60;
export const LIVE_BACKOFF_BASE_MS = 30_000;
export const LIVE_BACKOFF_MAX_MS = 30 * 60_000;
const HOUR_MS = 3_600_000;
const MAX_SESSION_TIMESTAMPS = 64;

export type LiveDeliverOutcome =
  | { status: "ok" }
  | { status: "relay-unsupported" }
  | { status: "rate-limited"; retryAfterSeconds?: number }
  | { status: "failed" };

interface DeviceLiveState {
  last: LiveSnapshot | null;
  lastSentBySession: Map<string, number>;
  resumed: boolean;
  highPriorityAt: number[];
  pending: LiveSnapshot | null;
  cancelTimer: (() => void) | null;
  backoffUntil: number;
  backoffAttempts: number;
  relayUnsupported: boolean;
}

export interface LiveDeliveryDeps {
  schedule: Schedule;
  now: () => number;
  newId: () => string;
  desktopName: () => string;
  activeDevices: () => { device: PairedDevice; push: PushRegistration }[];
  isDeviceConnected?: (deviceId: string) => boolean;
  remoteMinIntervalMs?: number;
  order?: LiveOrder;
  deliverApns: (device: PairedDevice, payload: LivePushPayload, meta: LiveWakeMeta) => Promise<LiveDeliverOutcome>;
  deliverFcm: (device: PairedDevice, payload: LivePushPayload) => Promise<LiveDeliverOutcome>;
}

function isUrgentState(state: LiveActivityState): boolean {
  return state === "waiting" || state === "question" || state === "yourTurn" || state === "done" || state === "error";
}

function sessionKeyOf(snapshot: LiveSnapshot): string {
  return `${snapshot.provider}\u0000${snapshot.sessionId}`;
}

function recordSessionSent(map: Map<string, number>, key: string, at: number): void {
  map.delete(key);
  map.set(key, at);
  while (map.size > MAX_SESSION_TIMESTAMPS) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
}

export function createLiveActivityController(deps: LiveDeliveryDeps) {
  const states = new Map<string, DeviceLiveState>();
  const minIntervalMs = deps.remoteMinIntervalMs ?? LIVE_REMOTE_MIN_INTERVAL_MS;
  const order = deps.order ?? createLiveOrder(deps.newId);
  let lastSessions: LiveSessionInput[] = [];
  let lastApprovals: LiveApprovalInput[] = [];
  let running = false;
  let dirty = false;

  function stateOf(deviceId: string): DeviceLiveState {
    let entry = states.get(deviceId);
    if (!entry) {
      entry = {
        last: null,
        lastSentBySession: new Map(),
        resumed: false,
        highPriorityAt: [],
        pending: null,
        cancelTimer: null,
        backoffUntil: 0,
        backoffAttempts: 0,
        relayUnsupported: false,
      };
      states.set(deviceId, entry);
    }
    return entry;
  }

  function clearTimer(entry: DeviceLiveState): void {
    entry.cancelTimer?.();
    entry.cancelTimer = null;
    entry.pending = null;
  }

  function priorityFor(entry: DeviceLiveState, state: LiveActivityState, at: number): 5 | 10 {
    if (!isUrgentState(state)) return 5;
    entry.highPriorityAt = entry.highPriorityAt.filter((ts) => at - ts < HOUR_MS);
    if (entry.highPriorityAt.length >= LIVE_HIGH_PRIORITY_HOURLY_CAP) return 5;
    entry.highPriorityAt.push(at);
    return 10;
  }

  async function pushToDevice(device: PairedDevice, push: PushRegistration, next: LiveSnapshot, ending: boolean): Promise<void> {
    const entry = stateOf(device.id);
    if (entry.relayUnsupported) return;
    if (deps.isDeviceConnected?.(device.id)) return;
    const at = deps.now();
    if (entry.backoffUntil > at) return;
    const tsSec = Math.floor(at / 1000);
    const priority = priorityFor(entry, next.state, at);
    const waiting = next.state === "waiting" || next.state === "question" || next.state === "yourTurn";
    const stamp = order.next();
    let outcome: LiveDeliverOutcome = { status: "failed" };

    if (push.platform === "apns") {
      if (!push.liveActivity || push.liveActivity.expiresAt <= at) return;
      const meta: LiveWakeMeta = ending
        ? { event: "end", timestamp: tsSec, dismissalDate: tsSec + LIVE_DISMISSAL_SECONDS, priority }
        : { event: "update", timestamp: tsSec, staleDate: tsSec + LIVE_STALE_SECONDS, relevanceScore: waiting ? 95 : 70, priority };
      outcome = await deps.deliverApns(device, buildLivePayload(next, at, { ...stamp }), meta);
    } else if (push.platform === "fcm") {
      outcome = await deps.deliverFcm(device, buildLivePayload(next, at, { id: deps.newId(), ...stamp }));
    }

    if (outcome.status === "relay-unsupported") {
      entry.relayUnsupported = true;
      clearTimer(entry);
      return;
    }
    if (outcome.status === "rate-limited") {
      const retryMs = (outcome.retryAfterSeconds ?? 0) * 1000;
      const expMs = LIVE_BACKOFF_BASE_MS * (2 ** Math.min(entry.backoffAttempts, 8));
      const delay = Math.min(LIVE_BACKOFF_MAX_MS, Math.max(retryMs, expMs));
      entry.backoffAttempts += 1;
      entry.backoffUntil = at + delay;
      clearTimer(entry);
      entry.cancelTimer = deps.schedule(() => {
        entry.cancelTimer = null;
        return drainSync().catch(() => undefined);
      }, delay);
      return;
    }
    if (outcome.status === "ok") {
      const sk = sessionKeyOf(next);
      if (ending) entry.lastSentBySession.delete(sk);
      else recordSessionSent(entry.lastSentBySession, sk, at);
      entry.backoffAttempts = 0;
      entry.backoffUntil = 0;
      entry.last = ending ? null : next;
    }
  }

  async function syncDevice(device: PairedDevice, push: PushRegistration): Promise<void> {
    if (!isLiveEnabledFor(push)) return;
    const entry = stateOf(device.id);
    if (entry.relayUnsupported) return;
    if (deps.isDeviceConnected?.(device.id)) {
      clearTimer(entry);
      entry.resumed = true;
      return;
    }
    const at = deps.now();
    if (entry.backoffUntil > at) return;
    const wasActive = entry.last !== null;
    const next = selectLiveSnapshot({
      sessions: lastSessions,
      approvals: lastApprovals,
      push,
      desktopName: deps.desktopName(),
      level: liveLevelFor(push),
      now: at,
      wasActive,
    });

    if (!next) {
      if (!wasActive || !entry.last) return;
      clearTimer(entry);
      const finished: LiveSnapshot = { ...entry.last, state: "done", category: "working", count: 0, signature: `done|${entry.last.provider}|${entry.last.sessionId}` };
      await pushToDevice(device, push, finished, true);
      return;
    }

    if (next.state === "error") {
      clearTimer(entry);
      await pushToDevice(device, push, next, true);
      return;
    }

    const resumed = entry.resumed;
    entry.resumed = false;
    if (!resumed && entry.last && entry.last.signature === next.signature) return;

    const sk = sessionKeyOf(next);
    const prevSent = entry.lastSentBySession.get(sk) ?? 0;
    if (prevSent > 0) {
      const waitMs = minIntervalMs - (at - prevSent);
      if (waitMs > 0) {
        entry.pending = next;
        if (!entry.cancelTimer) {
          entry.cancelTimer = deps.schedule(() => {
            entry.cancelTimer = null;
            entry.pending = null;
            return drainSync().catch(() => undefined);
          }, waitMs);
        }
        return;
      }
    }

    clearTimer(entry);
    await pushToDevice(device, push, next, false);
  }

  async function drainSync(): Promise<void> {
    if (running) {
      dirty = true;
      return;
    }
    running = true;
    try {
      do {
        dirty = false;
        const active = deps.activeDevices();
        const liveIds = new Set(active.map((item) => item.device.id));
        for (const [id, entry] of [...states]) {
          if (!liveIds.has(id)) {
            clearTimer(entry);
            states.delete(id);
          }
        }
        for (const { device, push } of active) {
          await syncDevice(device, push);
        }
      } while (dirty);
    } finally {
      running = false;
    }
  }

  return {
    async sync(sessions: readonly LiveSessionInput[], approvals: readonly LiveApprovalInput[]): Promise<void> {
      lastSessions = [...sessions];
      lastApprovals = [...approvals];
      await drainSync();
    },
    enqueue(sessions: readonly LiveSessionInput[], approvals: readonly LiveApprovalInput[]): void {
      lastSessions = [...sessions];
      lastApprovals = [...approvals];
      void drainSync().catch(() => undefined);
    },
    async resync(): Promise<void> {
      await drainSync().catch(() => undefined);
    },
    nextOrder(): { boot: string; seq: number } {
      return order.next();
    },
    async syncOne(device: PairedDevice, push: PushRegistration): Promise<void> {
      const entry = stateOf(device.id);
      entry.last = null;
      clearTimer(entry);
      await syncDevice(device, push);
    },
    drop(deviceId: string): void {
      const entry = states.get(deviceId);
      if (entry) clearTimer(entry);
      states.delete(deviceId);
    },
    markRelayUnsupported(deviceId: string): void {
      const entry = stateOf(deviceId);
      entry.relayUnsupported = true;
      clearTimer(entry);
    },
    isRelayUnsupported(deviceId: string): boolean {
      return states.get(deviceId)?.relayUnsupported === true;
    },
    backoffUntilOf(deviceId: string): number {
      return states.get(deviceId)?.backoffUntil ?? 0;
    },
    stop(): void {
      for (const entry of states.values()) clearTimer(entry);
      states.clear();
      lastSessions = [];
      lastApprovals = [];
      dirty = false;
    },
  };
}
