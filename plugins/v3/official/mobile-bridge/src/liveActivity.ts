import type {
  LiveActivityState,
  LivePushPayload,
  LiveWakeMeta,
  PairedDevice,
  PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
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

export const LIVE_COALESCE_MS = 15_000;
export const LIVE_HIGH_PRIORITY_HOURLY_CAP = 6;
export const LIVE_STALE_SECONDS = 30 * 60;
export const LIVE_DISMISSAL_SECONDS = 10 * 60;
const HOUR_MS = 3_600_000;

interface DeviceLiveState {
  last: LiveSnapshot | null;
  lastSentAt: number;
  highPriorityAt: number[];
  pending: LiveSnapshot | null;
  cancelTimer: (() => void) | null;
  relayUnsupported: boolean;
}

export interface LiveDeliveryDeps {
  schedule: Schedule;
  now: () => number;
  newId: () => string;
  desktopName: () => string;
  activeDevices: () => { device: PairedDevice; push: PushRegistration }[];
  deliverApns: (device: PairedDevice, payload: LivePushPayload, meta: LiveWakeMeta) => Promise<"ok" | "relay-unsupported" | "failed">;
  deliverFcm: (device: PairedDevice, payload: LivePushPayload) => Promise<"ok" | "relay-unsupported" | "failed">;
}

function isUrgentState(state: LiveActivityState): boolean {
  return state === "waiting" || state === "question" || state === "yourTurn" || state === "done" || state === "error";
}

export function createLiveActivityController(deps: LiveDeliveryDeps) {
  const states = new Map<string, DeviceLiveState>();
  let lastSessions: LiveSessionInput[] = [];
  let lastApprovals: LiveApprovalInput[] = [];

  function stateOf(deviceId: string): DeviceLiveState {
    let entry = states.get(deviceId);
    if (!entry) {
      entry = { last: null, lastSentAt: 0, highPriorityAt: [], pending: null, cancelTimer: null, relayUnsupported: false };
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
    const at = deps.now();
    const tsSec = Math.floor(at / 1000);
    const priority = priorityFor(entry, next.state, at);
    const alert = next.state === "waiting" || next.state === "question" || next.state === "yourTurn";
    let result: "ok" | "relay-unsupported" | "failed" = "failed";

    if (push.platform === "apns") {
      if (!push.liveActivity || push.liveActivity.expiresAt <= at) return;
      const meta: LiveWakeMeta = ending
        ? { event: "end", timestamp: tsSec, dismissalDate: tsSec + LIVE_DISMISSAL_SECONDS, priority }
        : { event: "update", timestamp: tsSec, staleDate: tsSec + LIVE_STALE_SECONDS, relevanceScore: alert ? 95 : 70, priority, ...(alert ? { alert: true } : {}) };
      result = await deps.deliverApns(device, buildLivePayload(next, at), meta);
    } else if (push.platform === "fcm") {
      result = await deps.deliverFcm(device, buildLivePayload(next, at, deps.newId()));
    }

    if (result === "relay-unsupported") {
      entry.relayUnsupported = true;
      clearTimer(entry);
      return;
    }
    if (result === "ok") {
      entry.lastSentAt = at;
      entry.last = ending ? null : next;
    }
  }

  async function syncDevice(device: PairedDevice, push: PushRegistration): Promise<void> {
    if (!isLiveEnabledFor(push)) return;
    const entry = stateOf(device.id);
    if (entry.relayUnsupported) return;
    const at = deps.now();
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

    if (entry.last && entry.last.signature === next.signature) return;

    const categoryOnlyChange =
      Boolean(entry.last)
      && entry.last?.state === "working"
      && next.state === "working"
      && entry.last.provider === next.provider
      && entry.last.sessionId === next.sessionId
      && entry.last.count === next.count
      && entry.last.title === next.title;

    if (categoryOnlyChange) {
      const waitMs = LIVE_COALESCE_MS - (at - entry.lastSentAt);
      if (waitMs > 0) {
        entry.pending = next;
        if (!entry.cancelTimer) {
          entry.cancelTimer = deps.schedule(() => {
            entry.cancelTimer = null;
            const queued = entry.pending;
            entry.pending = null;
            if (!queued) return;
            const live = deps.activeDevices().find((item) => item.device.id === device.id);
            if (live) void pushToDevice(live.device, live.push, queued, false);
          }, waitMs);
        }
        return;
      }
    }

    clearTimer(entry);
    await pushToDevice(device, push, next, false);
  }

  return {
    async sync(sessions: readonly LiveSessionInput[], approvals: readonly LiveApprovalInput[]): Promise<void> {
      lastSessions = [...sessions];
      lastApprovals = [...approvals];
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
    stop(): void {
      for (const entry of states.values()) clearTimer(entry);
      states.clear();
      lastSessions = [];
      lastApprovals = [];
    },
  };
}

export async function applyLiveToken(options: {
  device: PairedDevice;
  gatewayUrl: string | null;
  room: string;
  now: number;
  params: { activityId: string; token: string; environment: "production" | "sandbox"; frequentPushes?: boolean };
  patch: (push: PushRegistration) => void;
  grant: (params: { platform: "apns"; token: string; environment: "production" | "sandbox"; language: "zh" | "en"; room: string; purpose: "la" }) => Promise<{ salt: string; result: { ok: boolean; status: number; code?: string; retryable?: boolean; grant?: string; expiresAt?: number } }>;
  revokeLive: (liveReg: NonNullable<PushRegistration["liveActivity"]>) => Promise<void>;
  onRelayUnsupported: () => void;
  onCleared: () => void;
  onRegistered: (push: PushRegistration) => Promise<void>;
}) {
  const push = options.device.push;
  if (!push) return { registered: false, reason: "NOT_REGISTERED" };
  const previous = push.liveActivity;
  if (!options.params.token) {
    if (previous) {
      const rest = { ...push };
      delete rest.liveActivity;
      options.patch(rest);
      void options.revokeLive(previous);
    }
    options.onCleared();
    return { registered: false };
  }
  if (!options.gatewayUrl) return { registered: false, reason: "NO_GATEWAY" };
  if (push.platform !== "apns") return { registered: false, reason: "UNSUPPORTED_PLATFORM" };
  const { salt, result } = await options.grant({
    platform: "apns",
    token: options.params.token,
    environment: options.params.environment,
    language: push.language,
    room: options.room,
    purpose: "la",
  });
  if (!result.ok || !result.grant || !result.expiresAt) {
    if (result.status === 400 && (result.code === "UNEXPECTED_FIELD" || result.code === "INVALID_PURPOSE")) {
      options.onRelayUnsupported();
      return { registered: false, reason: "RELAY_TOO_OLD" };
    }
    throw Object.assign(new Error(`push gateway answered ${result.status}${result.code ? ` ${result.code}` : ""}`), {
      code: result.retryable ? "GATEWAY_UNAVAILABLE" : "GATEWAY_REJECTED",
    });
  }
  const liveActivity: NonNullable<PushRegistration["liveActivity"]> = {
    activityId: options.params.activityId,
    environment: options.params.environment,
    grant: result.grant,
    salt,
    gateway: options.gatewayUrl,
    expiresAt: result.expiresAt,
    registeredAt: options.now,
    ...(options.params.frequentPushes !== undefined ? { frequentPushes: options.params.frequentPushes } : {}),
  };
  const next: PushRegistration = { ...push, liveActivity };
  options.patch(next);
  if (previous && previous.grant !== liveActivity.grant) void options.revokeLive(previous);
  await options.onRegistered(next);
  return { registered: true, activityId: liveActivity.activityId, expiresAt: liveActivity.expiresAt };
}

export function createLiveBridge(options: {
  gateway: () => { listDevices(): PairedDevice[]; patchDevice(id: string, patch: Partial<PairedDevice>): PairedDevice | null } | null;
  room: string | (() => string);
  desktopName: () => string;
  schedule: Schedule;
  now: () => number;
  delivery: {
    url: () => string | null;
    newId: () => string;
    grant: (device: PairedDevice, gatewayUrl: string, params: { platform: "apns"; token: string; environment: "production" | "sandbox"; language: "zh" | "en"; room: string; purpose: "la" }) => Promise<{ salt: string; result: { ok: boolean; status: number; code?: string; retryable?: boolean; grant?: string; expiresAt?: number } }>;
    deliverLiveApns: LiveDeliveryDeps["deliverApns"];
    deliverLiveFcm: LiveDeliveryDeps["deliverFcm"];
    revokeLiveGrant: (device: PairedDevice, liveReg: NonNullable<PushRegistration["liveActivity"]>) => Promise<void>;
  };
  activeRegistration: (push: PushRegistration | undefined, gateway: string, at: number) => PushRegistration | null;
}) {
  const controller = createLiveActivityController({
    schedule: options.schedule,
    now: options.now,
    newId: options.delivery.newId,
    desktopName: options.desktopName,
    activeDevices: () => {
      const gatewayUrl = options.delivery.url();
      const list = options.gateway()?.listDevices() ?? [];
      return gatewayUrl ? list.flatMap((device) => {
        const push = options.activeRegistration(device.push, gatewayUrl, options.now());
        return push && isLiveEnabledFor(push) ? [{ device, push }] : [];
      }) : [];
    },
    deliverApns: options.delivery.deliverLiveApns,
    deliverFcm: options.delivery.deliverLiveFcm,
  });

  return {
    ...controller,
    async setToken(deviceId: string, params: { activityId: string; token: string; environment: "production" | "sandbox"; frequentPushes?: boolean }) {
      const gateway = options.gateway();
      const device = gateway?.listDevices().find((item) => item.id === deviceId);
      if (!gateway || !device) throw Object.assign(new Error("this phone is not paired"), { code: "NOT_PAIRED" });
      const room = typeof options.room === "function" ? options.room() : options.room;
      const gatewayUrl = options.delivery.url();
      return applyLiveToken({
        device,
        gatewayUrl,
        room,
        now: options.now(),
        params,
        patch: (next) => gateway.patchDevice(deviceId, { push: next }),
        grant: (grantParams) => options.delivery.grant(device, gatewayUrl as string, grantParams),
        revokeLive: (liveReg) => options.delivery.revokeLiveGrant(device, liveReg),
        onRelayUnsupported: () => controller.markRelayUnsupported(deviceId),
        onCleared: () => controller.drop(deviceId),
        onRegistered: (next) => controller.syncOne({ ...device, push: next }, next),
      });
    },
  };
}
