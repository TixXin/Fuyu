import type { AgentSessionsAnswer, MobileApprovalsListAnswer } from "../core/client.ts";
import type { LiveNativePayload, LiveSupportInfo, LiveTokenEvent } from "../core/pushNative.ts";
import { decideLiveTransition, selectPhoneLiveState, type PhoneLiveSnapshot } from "./liveActivityModel.ts";
import { livePrefsOf, mutedSessionsOf, type PushPrefs } from "./prefs.ts";

export const PREVIEW_DESKTOP_ID = "fuyu-live-preview";
export const RECONNECT_RESYNC_MIN_INTERVAL_MS = 30_000;

type ActiveEntry = { desktopId: string; activityId: string; signature: string; lastSnapshot: PhoneLiveSnapshot; usePushToken: boolean };
type LiveOrderStamp = { boot?: string; seq?: number };
export type LiveRpcLike = { request<T = unknown>(method: string, params?: Record<string, unknown>): Promise<T>; on(event: string, listener: () => void): () => void };
export type LiveComputerLike = { id: string; state: string; epoch: number; paired: { desktop: { name?: string | null } } };
export type LiveConnectionLike = { subscribe(listener: () => void): () => void; snapshot(): { demo: boolean; computers: LiveComputerLike[] }; rpcFor(id: string): LiveRpcLike | null };
export type LiveNativeLike = {
  liveSupported?(): LiveSupportInfo;
  startLiveActivity?(payload: LiveNativePayload): Promise<{ ok: boolean; activityId?: string; frequentPushes?: boolean; code?: string; message?: string }>;
  updateLiveActivity?(payload: LiveNativePayload): Promise<boolean>;
  endLiveActivity?(payload: Partial<LiveNativePayload> & { desktopId: string }): Promise<boolean>;
  addListener?(event: "onLiveToken", listener: (payload: LiveTokenEvent) => void): { remove(): void };
};
export type LiveActivityControllerDeps = {
  platform: "ios" | "android" | "web";
  now: () => number;
  schedule: (run: () => void, ms: number) => () => void;
  appActive: () => boolean;
  subscribeApp: (listener: (state: string) => void) => () => void;
  isDev: boolean;
  reconnectThrottleMs?: number;
  connection: LiveConnectionLike;
  prefs: { get(): PushPrefs; subscribe(listener: () => void): () => void };
  native: LiveNativeLike | null;
};

export function readLiveSupportFrom(native: Pick<LiveNativeLike, "liveSupported"> | null | undefined): LiveSupportInfo {
  try {
    const info = native?.liveSupported?.();
    if (info && typeof info.supported === "boolean") return info;
  } catch {
    return { supported: false, enabled: false, frequentPushes: false };
  }
  return { supported: false, enabled: false, frequentPushes: false };
}

function toNativePayload(desktopId: string, snapshot: PhoneLiveSnapshot, usePushToken: boolean, now: number, order: LiveOrderStamp = {}): LiveNativePayload {
  return {
    desktopId,
    ts: now,
    ...(order.seq !== undefined && order.boot ? { seq: order.seq, boot: order.boot } : {}),
    state: snapshot.state,
    agent: snapshot.agent,
    category: snapshot.category,
    count: snapshot.count,
    startedAt: snapshot.startedAt,
    computer: snapshot.computer,
    ...(snapshot.title ? { title: snapshot.title } : {}),
    screen: snapshot.screen,
    provider: snapshot.provider,
    sessionId: snapshot.sessionId,
    ...(snapshot.approvalId ? { approvalId: snapshot.approvalId } : {}),
    usePushToken,
  };
}

export function createLiveActivityController(deps: LiveActivityControllerDeps) {
  const reconnectThrottleMs = deps.reconnectThrottleMs ?? RECONNECT_RESYNC_MIN_INTERVAL_MS;
  let started = false;
  const active = new Map<string, ActiveEntry>();
  const idleCleaned = new Set<string>();
  const offs = new Map<string, Array<() => void>>();
  const epochs = new Map<string, number>();
  const seenOnline = new Set<string>();
  const disconnected = new Set<string>();
  const reconnectResync = new Set<string>();
  const forceResync = new Set<string>();
  const lastReconnectResyncAt = new Map<string, number>();
  const reconnectTimers = new Map<string, () => void>();
  const running = new Set<string>();
  const pendingRefresh = new Set<string>();
  const pendingEnd = new Set<string>();
  const waiters = new Map<string, Array<() => void>>();
  let tokenSub: { remove(): void } | null = null;
  let connUnsub: (() => void) | null = null;
  let prefsUnsub: (() => void) | null = null;
  let appUnsub: (() => void) | null = null;

  const cancelReconnectTimer = (desktopId: string) => {
    reconnectTimers.get(desktopId)?.();
    reconnectTimers.delete(desktopId);
  };

  const clearResyncState = (desktopId: string) => {
    reconnectResync.delete(desktopId);
    forceResync.delete(desktopId);
    cancelReconnectTimer(desktopId);
  };

  const stamp = async (desktopId: string): Promise<LiveOrderStamp> => {
    const rpc = deps.connection.rpcFor(desktopId);
    if (!rpc || deps.connection.snapshot().demo) return {};
    const answer = await rpc.request<{ boot?: unknown; seq?: unknown }>("push.liveOrder").catch(() => null);
    if (answer && typeof answer.boot === "string" && answer.boot && typeof answer.seq === "number" && Number.isSafeInteger(answer.seq) && answer.seq > 0) {
      return { boot: answer.boot, seq: answer.seq };
    }
    return {};
  };

  const sendLiveToken = async (desktopId: string, params: Record<string, unknown>): Promise<void> => {
    if (deps.connection.snapshot().demo || !desktopId || desktopId === PREVIEW_DESKTOP_ID) return;
    const rpc = deps.connection.rpcFor(desktopId);
    if (!rpc) return;
    await rpc.request("push.liveToken", { ...params, environment: deps.isDev ? "sandbox" : "production" }).catch(() => undefined);
  };

  const pushUpdateOrRestart = async (desktopId: string, current: ActiveEntry, next: PhoneLiveSnapshot, now: number, order: LiveOrderStamp, dropOnIosFail: boolean) => {
    const payload = toNativePayload(desktopId, next, current.usePushToken, now, order);
    const updated = await deps.native?.updateLiveActivity?.(payload).catch(() => false);
    if (updated) {
      active.set(desktopId, { ...current, signature: next.signature, lastSnapshot: next });
      return;
    }
    if (deps.platform === "ios" && deps.appActive()) {
      const restarted = await deps.native?.startLiveActivity?.(payload).catch(() => null);
      if (restarted?.ok && restarted.activityId) {
        active.set(desktopId, { desktopId, activityId: restarted.activityId, signature: next.signature, lastSnapshot: next, usePushToken: current.usePushToken });
        return;
      }
      if (dropOnIosFail) {
        active.delete(desktopId);
        return;
      }
    }
    if (!dropOnIosFail) active.set(desktopId, { ...current, signature: next.signature, lastSnapshot: next });
  };

  const executeEndDesktop = async (desktopId: string): Promise<void> => {
    clearResyncState(desktopId);
    const current = active.get(desktopId);
    active.delete(desktopId);
    await deps.native?.endLiveActivity?.({ desktopId, dismissAfterSeconds: 0 }).catch(() => false);
    if (current?.usePushToken) void sendLiveToken(desktopId, { activityId: current.activityId, token: "" });
  };

  const executeRefreshDesktop = async (desktopId: string): Promise<void> => {
    const support = readLiveSupportFrom(deps.native);
    if (!support.supported) return;
    const snap = deps.connection.snapshot();
    const comp = snap.computers.find((item) => item.id === desktopId);
    if (!comp || comp.state !== "online") return;
    const rpc = deps.connection.rpcFor(desktopId);
    if (!rpc) return;
    if (!livePrefsOf(deps.prefs.get(), desktopId).enabled) {
      await executeEndDesktop(desktopId);
      return;
    }

    const [sessionsRes, approvalsRes] = await Promise.all([
      rpc.request<AgentSessionsAnswer>("agents.sessions").catch(() => null),
      rpc.request<MobileApprovalsListAnswer>("approvals.list").catch(() => null),
    ]);
    if (!sessionsRes) return;

    const latestSnap = deps.connection.snapshot();
    const latestComp = latestSnap.computers.find((item) => item.id === desktopId);
    if (!latestComp || latestComp.state !== "online") return;

    const prefs = deps.prefs.get();
    const livePrefs = livePrefsOf(prefs, desktopId);
    const current = active.get(desktopId);
    if (!livePrefs.enabled) {
      await executeEndDesktop(desktopId);
      return;
    }

    const now = deps.now();
    const next = selectPhoneLiveState({
      desktopName: latestComp.paired.desktop.name || "Fuyu",
      sessions: sessionsRes.sessions ?? [],
      approvals: approvalsRes?.approvals ?? [],
      mutedSessions: mutedSessionsOf(prefs, desktopId),
      level: livePrefs.level,
      now,
      tracked: current?.lastSnapshot ?? null,
    });

    const action = decideLiveTransition({
      appActive: deps.appActive(),
      enabled: livePrefs.enabled,
      supported: support.supported && support.enabled,
      currentActive: Boolean(current),
      lastSignature: current?.signature ?? null,
      next,
    });

    const usePushToken = !latestSnap.demo;
    if (action === "start" && next) {
      clearResyncState(desktopId);
      idleCleaned.delete(desktopId);
      const order = await stamp(desktopId);
      if (!latestSnap.demo && !deps.connection.rpcFor(desktopId)) return;
      const startedRes = await deps.native?.startLiveActivity?.(toNativePayload(desktopId, next, usePushToken, now, order)).catch(() => null);
      if (startedRes?.ok && startedRes.activityId) {
        active.set(desktopId, { desktopId, activityId: startedRes.activityId, signature: next.signature, lastSnapshot: next, usePushToken });
      }
    } else if (action === "update" && next && current) {
      clearResyncState(desktopId);
      const order = await stamp(desktopId);
      if (!latestSnap.demo && !deps.connection.rpcFor(desktopId)) return;
      await pushUpdateOrRestart(desktopId, current, next, now, order, false);
    } else if ((action === "end-done" || action === "end-error") && current) {
      clearResyncState(desktopId);
      const dismissAfterSeconds = deps.platform === "android" ? 0 : 600;
      if (dismissAfterSeconds === 0) {
        await deps.native?.endLiveActivity?.({ desktopId, dismissAfterSeconds: 0 }).catch(() => false);
      } else {
        const finalSnap: PhoneLiveSnapshot = next ?? { ...current.lastSnapshot, state: "done", category: "working", count: 0 };
        await deps.native?.endLiveActivity?.({ ...toNativePayload(desktopId, finalSnap, current.usePushToken, now, await stamp(desktopId)), dismissAfterSeconds }).catch(() => false);
      }
      active.delete(desktopId);
      idleCleaned.add(desktopId);
      if (current.usePushToken) void sendLiveToken(desktopId, { activityId: current.activityId, token: "" });
    } else if (action === "end-immediate") {
      await executeEndDesktop(desktopId);
    } else if (action === "noop" && next && next.state !== "error" && current && livePrefs.enabled && support.supported && support.enabled && (forceResync.has(desktopId) || reconnectResync.has(desktopId))) {
      if (!forceResync.has(desktopId)) {
        const lastAt = lastReconnectResyncAt.get(desktopId);
        const waitMs = lastAt === undefined ? 0 : reconnectThrottleMs - (now - lastAt);
        if (waitMs > 0) {
          if (!reconnectTimers.has(desktopId)) {
            reconnectTimers.set(desktopId, deps.schedule(() => {
              reconnectTimers.delete(desktopId);
              void refreshDesktop(desktopId);
            }, waitMs));
          }
          return;
        }
      }
      const order = await stamp(desktopId);
      if (!latestSnap.demo && !deps.connection.rpcFor(desktopId)) return;
      const wasReconnect = reconnectResync.has(desktopId);
      clearResyncState(desktopId);
      if (wasReconnect) lastReconnectResyncAt.set(desktopId, now);
      await pushUpdateOrRestart(desktopId, current, next, now, order, true);
    } else if (!next && !current && !idleCleaned.has(desktopId)) {
      clearResyncState(desktopId);
      idleCleaned.add(desktopId);
      await deps.native?.endLiveActivity?.({ desktopId, dismissAfterSeconds: 0 }).catch(() => false);
    }
  };

  const drainDesktop = (desktopId: string): Promise<void> => {
    const done = new Promise<void>((resolve) => {
      const list = waiters.get(desktopId) ?? [];
      list.push(resolve);
      waiters.set(desktopId, list);
    });
    if (running.has(desktopId)) return done;
    running.add(desktopId);
    void (async () => {
      try {
        while (pendingEnd.has(desktopId) || pendingRefresh.has(desktopId)) {
          if (pendingEnd.delete(desktopId)) await executeEndDesktop(desktopId);
          if (pendingRefresh.delete(desktopId)) await executeRefreshDesktop(desktopId);
        }
      } finally {
        running.delete(desktopId);
        const list = waiters.get(desktopId) ?? [];
        waiters.delete(desktopId);
        for (const resolve of list) resolve();
      }
    })();
    return done;
  };

  const refreshDesktop = (desktopId: string): Promise<void> => {
    pendingRefresh.add(desktopId);
    return drainDesktop(desktopId);
  };

  const endDesktop = (desktopId: string): Promise<void> => {
    clearResyncState(desktopId);
    pendingEnd.add(desktopId);
    return drainDesktop(desktopId);
  };

  const attach = (desktopId: string) => {
    for (const off of offs.get(desktopId) ?? []) off();
    const rpc = deps.connection.rpcFor(desktopId);
    offs.set(desktopId, rpc ? [
      rpc.on("agents.changed", () => void refreshDesktop(desktopId)),
      rpc.on("approvals.arrived", () => void refreshDesktop(desktopId)),
      rpc.on("approvals.closed", () => void refreshDesktop(desktopId)),
    ] : []);
  };

  const onConnection = () => {
    const snap = deps.connection.snapshot();
    const liveIds = new Set(snap.computers.map((item) => item.id));
    for (const comp of snap.computers) {
      if (comp.state === "online") {
        if (epochs.get(comp.id) !== comp.epoch) {
          const reconnected = disconnected.delete(comp.id) || seenOnline.has(comp.id);
          seenOnline.add(comp.id);
          epochs.set(comp.id, comp.epoch);
          attach(comp.id);
          if (reconnected && active.has(comp.id)) reconnectResync.add(comp.id);
          void refreshDesktop(comp.id);
        }
      } else {
        epochs.delete(comp.id);
        if (seenOnline.has(comp.id) || active.has(comp.id)) disconnected.add(comp.id);
        cancelReconnectTimer(comp.id);
      }
    }
    for (const id of [...offs.keys()]) {
      if (liveIds.has(id)) continue;
      for (const off of offs.get(id) ?? []) off();
      offs.delete(id);
      epochs.delete(id);
      seenOnline.delete(id);
      disconnected.delete(id);
      lastReconnectResyncAt.delete(id);
      clearResyncState(id);
      void endDesktop(id);
    }
  };

  return {
    start() {
      if (started) return;
      started = true;
      tokenSub = deps.native?.addListener?.("onLiveToken", (event) => {
        void sendLiveToken(event.desktopId, {
          activityId: event.activityId,
          token: event.token,
          ...(typeof event.frequentPushes === "boolean" ? { frequentPushes: event.frequentPushes } : {}),
        });
      }) ?? null;
      connUnsub = deps.connection.subscribe(() => onConnection());
      prefsUnsub = deps.prefs.subscribe(() => {
        const prefs = deps.prefs.get();
        for (const comp of deps.connection.snapshot().computers) {
          if (!livePrefsOf(prefs, comp.id).enabled) void endDesktop(comp.id);
          else if (comp.state === "online") void refreshDesktop(comp.id);
        }
      });
      appUnsub = deps.subscribeApp((state) => {
        if (state === "active") {
          for (const comp of deps.connection.snapshot().computers) {
            if (comp.state === "online") void refreshDesktop(comp.id);
          }
        }
      });
      onConnection();
    },
    stop() {
      started = false;
      tokenSub?.remove();
      connUnsub?.();
      prefsUnsub?.();
      appUnsub?.();
      tokenSub = null;
      connUnsub = null;
      prefsUnsub = null;
      appUnsub = null;
      for (const list of offs.values()) for (const off of list) off();
      offs.clear();
      for (const cancel of reconnectTimers.values()) cancel();
      reconnectTimers.clear();
    },
    onNotificationsCleared() {
      for (const desktopId of active.keys()) {
        forceResync.add(desktopId);
        void refreshDesktop(desktopId);
      }
    },
    refreshDesktop,
    endDesktop,
  };
}
