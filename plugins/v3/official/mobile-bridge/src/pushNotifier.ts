import type {
  DesktopGateway,
  Identity,
  PairedDevice,
  PushKind,
  PushRegistration,
  PushSessionRef,
} from "../../../../../packages/mobile-client/src/index.mjs";
import type { QuotaAlertEvent } from "./agentUsage.ts";
import { createLiveBridge, isLiveEnabledFor } from "./liveActivity.ts";
import type { BridgeConfig } from "./model.ts";
import { createSessionCoalescer, SESSION_COALESCE_MS, SESSION_COOLDOWN_MS } from "./pushCoalesce.ts";
import { createPushDelivery, PUSH_TTL_SECONDS } from "./pushDelivery.ts";
import {
  canonicalPushProvider,
  FOREGROUND,
  isAway,
  kindEnabledFor,
  sessionMuteKey,
  shouldSuppressForMute,
  shouldSuppressForPresence,
  VIEWING,
} from "./pushPrefs.ts";
import type { Schedule } from "./pushQueue.ts";
import { activeRegistration, type LiveTokenParams, type RegisterParams, type SetPrefsParams } from "./pushRecord.ts";
import { approvalNotice, closedNotice, quotaAlertNotice, sessionNotice } from "./pushText.ts";

export { FOREGROUND, isAway, PUSH_TTL_SECONDS, SESSION_COALESCE_MS, SESSION_COOLDOWN_MS, shouldSuppressForPresence, VIEWING };
const MAX_APPROVALS = 200;

interface ApprovalItem { id: number; kind?: string; agent?: string; sessionId?: string; toolName?: string; toolInput?: unknown; questions?: unknown }
interface ApprovalEvent { approval?: ApprovalItem }
interface ApprovalEntry { approval: { id: number; kind: string; agent: string; sessionId: string; toolName: string; toolInput: unknown; questions?: unknown }; pushId: string; collapseId: string; devices: Set<string> }
interface ClosedEvent { id?: number; decision?: string }
interface SessionEntry { key: string; provider: string; sessionId: string; title: string | null; light: string; lastReply?: string; turnStartedAt?: number; updatedAt?: number; activityKind?: string; pendingApprovals?: number }
interface PendingSessionNotice { kind: "attention" | "done" | "error"; session: SessionEntry }

export interface NotifierOptions {
  gateway(): DesktopGateway | null;
  identity: Identity;
  desktopId: string;
  room: string | (() => string);
  desktopName(): string;
  config(): BridgeConfig;
  accessCode(): string | null;
  sessions(): Promise<{ sessions: SessionEntry[] }>;
  pending?(): Promise<number[]>;
  schedule: Schedule;
  now?: () => number;
  coalesceMs?: number;
  cooldownMs?: number;
  onNeedsQuota?: (needed: boolean) => void;
  fetchImpl?: typeof fetch;
}

function failure(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

export function transition(before: string, after: string): "attention" | "done" | "error" | null {
  if (before === "working" && after === "done") return "done";
  if (before === "working" && after === "yourTurn") return "attention";
  if (after === "failed" && before !== "failed") return "error";
  return null;
}

export function createPushNotifier(options: NotifierOptions) {
  const now = options.now ?? (() => Date.now());
  const approvals = new Map<number, ApprovalEntry>();
  let baseline: Map<string, string> | null = null;
  let lastSessions: SessionEntry[] = [];
  let busy = false;
  let dirty = false;
  let backfilling = false;
  let backfillAgain = false;
  let quotaNeeded: boolean | null = null;

  const devices = () => options.gateway()?.listDevices() ?? [];
  const delivery = createPushDelivery({
    identity: options.identity,
    desktopId: options.desktopId,
    config: options.config,
    accessCode: options.accessCode,
    schedule: options.schedule,
    now,
    fetchImpl: options.fetchImpl,
    onGone: (deviceId) => {
      void options.gateway()?.patchDevice(deviceId, { push: undefined });
      syncQuotaNeed();
    },
  });

  function wantsQuota(): boolean {
    const gatewayUrl = delivery.url();
    return Boolean(gatewayUrl) && devices().some((device) => {
      const push = activeRegistration(device.push, gatewayUrl, now());
      return Boolean(push && kindEnabledFor(push, "error"));
    });
  }

  function syncQuotaNeed(): void {
    const needed = wantsQuota();
    if (needed === quotaNeeded) return;
    quotaNeeded = needed;
    options.onNeedsQuota?.(needed);
  }

  const live = createLiveBridge({ gateway: options.gateway, room: options.room, desktopName: options.desktopName, schedule: options.schedule, now, delivery, activeRegistration });
  const syncLive = () => live.sync(lastSessions, [...approvals.values()].map((item) => item.approval));

  const coalescer = createSessionCoalescer<PendingSessionNotice>({
    schedule: options.schedule,
    now,
    newId: delivery.newId,
    coalesceMs: options.coalesceMs,
    cooldownMs: options.cooldownMs,
    onFlush: async (trackKey, item) => {
      const target = { provider: item.session.provider, sessionId: item.session.sessionId };
      for (const device of recipients(item.kind, target)) {
        const wake = coalescer.wakeFor(trackKey, device.id);
        await delivery.deliver(device, sessionNotice(item.kind, item.session, options.desktopName(), device.push?.language ?? "en"), wake);
      }
    },
  });

  function recipients(kind: PushKind, target?: PushSessionRef | null): PairedDevice[] {
    const gateway = options.gateway();
    const gatewayUrl = delivery.url();
    if (!gateway || !gatewayUrl) return [];
    const live = gateway.activeSessions();
    return gateway.listDevices().filter((device) => {
      const push = activeRegistration(device.push, gatewayUrl, now());
      return Boolean(push && kindEnabledFor(push, kind) && !shouldSuppressForMute(push, kind, target) && !shouldSuppressForPresence(live, device.id, target));
    });
  }

  function approvalTarget(approval: { agent: string; sessionId: string }): PushSessionRef | null {
    return approval.agent && approval.sessionId ? { provider: approval.agent, sessionId: approval.sessionId } : null;
  }

  async function approvalArrived(event: ApprovalEvent | ApprovalItem | null | undefined): Promise<void> {
    const raw: ApprovalItem | undefined = event && typeof event === "object"
      ? ("approval" in event ? event.approval : "id" in event ? event : undefined)
      : undefined;
    if (!raw || typeof raw.id !== "number") return;
    const approval = { id: raw.id, kind: raw.kind ?? "permission", agent: raw.agent ?? "", sessionId: raw.sessionId ?? "", toolName: raw.toolName ?? "", toolInput: raw.toolInput, ...(raw.questions !== undefined ? { questions: raw.questions } : {}) };
    const target = approvalTarget(approval);
    if (target) coalescer.cancel(sessionMuteKey(target));
    let entry = approvals.get(approval.id);
    if (!entry) {
      entry = { approval, pushId: delivery.newId(), collapseId: delivery.newId(), devices: new Set() };
      approvals.set(approval.id, entry);
      if (approvals.size > MAX_APPROVALS) approvals.delete(approvals.keys().next().value as number);
    }
    await sendApproval(entry);
    await syncLive();
  }

  async function sendApproval(entry: ApprovalEntry): Promise<void> {
    const target = approvalTarget(entry.approval);
    for (const device of recipients("approval", target)) {
      if (entry.devices.has(device.id)) continue;
      entry.devices.add(device.id);
      const notice = approvalNotice(entry.approval, options.desktopName(), device.push?.language ?? "en");
      if (!(await delivery.deliver(device, notice, { kind: "alert", collapseId: entry.collapseId, id: entry.pushId }))) entry.devices.delete(device.id);
    }
  }

  async function stillWaiting(): Promise<Set<number> | null | undefined> {
    if (!options.pending) return undefined;
    try {
      return new Set(await options.pending());
    } catch {
      return null;
    }
  }

  async function backfill(): Promise<void> {
    if (approvals.size === 0) return;
    if (backfilling) {
      backfillAgain = true;
      return;
    }
    backfilling = true;
    try {
      do {
        backfillAgain = false;
        const waiting = await stillWaiting();
        if (waiting === null) break;
        for (const [id, entry] of [...approvals]) {
          if (waiting && !waiting.has(id)) continue;
          if (approvals.get(id) === entry) await sendApproval(entry);
        }
      } while (backfillAgain);
    } finally {
      backfilling = false;
    }
  }

  async function approvalClosed(event: ClosedEvent | null | undefined): Promise<void> {
    if (!event || typeof event.id !== "number") return;
    const entry = approvals.get(event.id);
    approvals.delete(event.id);
    if (!entry || entry.devices.size === 0) return syncLive();
    const activeSessions = options.gateway()?.activeSessions() ?? [];
    for (const device of devices()) {
      if (!entry.devices.has(device.id) || !isAway(activeSessions, device.id)) continue;
      await delivery.deliver(device, closedNotice(event.decision, device.push?.language ?? "en"), { kind: "update", collapseId: entry.collapseId, closes: entry.pushId });
    }
    await syncLive();
  }

  function wantsSessions(): boolean {
    const gatewayUrl = delivery.url();
    return Boolean(gatewayUrl) && devices().some((device) => {
      const push = activeRegistration(device.push, gatewayUrl, now());
      return Boolean(push && (kindEnabledFor(push, "attention") || kindEnabledFor(push, "done") || kindEnabledFor(push, "error") || isLiveEnabledFor(push)));
    });
  }

  async function compare(list: SessionEntry[]): Promise<void> {
    lastSessions = list;
    const previous = baseline;
    baseline = new Map(list.map((session) => [session.key, session.light]));
    await syncLive();
    if (!previous) return;
    for (const session of list) {
      const trackKey = sessionMuteKey(session);
      if (session.light === "working") {
        coalescer.cancel(trackKey);
        continue;
      }
      const before = previous.get(session.key);
      const kind = before === undefined ? null : transition(before, session.light);
      if (!kind) continue;
      await coalescer.queue(trackKey, { kind, session });
    }
  }

  async function agentsChanged(): Promise<void> {
    if (!wantsSessions()) {
      baseline = null;
      return;
    }
    if (busy) {
      dirty = true;
      return;
    }
    busy = true;
    try {
      do {
        dirty = false;
        const answer = await options.sessions();
        await compare(Array.isArray(answer?.sessions) ? answer.sessions : []);
      } while (dirty);
    } catch {
      baseline = null;
    } finally {
      busy = false;
    }
  }

  async function quotaAlert(alert: QuotaAlertEvent): Promise<void> {
    if (!alert || alert.level !== "exhausted") return;
    const canonical = canonicalPushProvider(alert.provider);
    let failedSession = lastSessions.find((item) => canonicalPushProvider(item.provider) === canonical && item.light === "failed");
    if (!failedSession) {
      try {
        const answer = await options.sessions();
        lastSessions = Array.isArray(answer?.sessions) ? answer.sessions : [];
        failedSession = lastSessions.find((item) => canonicalPushProvider(item.provider) === canonical && item.light === "failed");
      } catch {
        failedSession = undefined;
      }
    }
    const target: PushSessionRef | null = failedSession ? { provider: failedSession.provider, sessionId: failedSession.sessionId } : null;
    const trackKey = target ? sessionMuteKey(target) : `quota\u0000${canonical}`;
    if (target) coalescer.cancel(trackKey);
    for (const device of recipients("error", target)) {
      const wake = coalescer.wakeFor(trackKey, device.id);
      await delivery.deliver(device, quotaAlertNotice(alert, options.desktopName(), device.push?.language ?? "en", target, now()), wake);
    }
  }

  async function register(deviceId: string, params: RegisterParams) {
    const gatewayUrl = delivery.url();
    if (!gatewayUrl) return { registered: false, reason: "NO_GATEWAY" };
    const gateway = options.gateway();
    const device = gateway?.listDevices().find((item) => item.id === deviceId);
    if (!gateway || !device) throw failure("NOT_PAIRED", "this phone is not paired");
    const activeRoom = typeof options.room === "function" ? options.room() : options.room;
    const { salt, result } = await delivery.grant(device, gatewayUrl, { ...params, room: activeRoom });
    if (!result.ok || !result.grant || !result.expiresAt) {
      throw failure(result.retryable ? "GATEWAY_UNAVAILABLE" : "GATEWAY_REJECTED", `push gateway answered ${result.status}${result.code ? ` ${result.code}` : ""}`);
    }
    const push: PushRegistration = {
      platform: params.platform,
      environment: params.environment,
      language: params.language,
      kinds: params.kinds,
      ...(params.mutedSessions !== undefined ? { mutedSessions: params.mutedSessions } : {}),
      ...(params.prefsVersion !== undefined ? { prefsVersion: params.prefsVersion } : {}),
      ...(params.live !== undefined ? { live: params.live } : device.push?.live ? { live: device.push.live } : {}),
      ...(device.push?.liveActivity && device.push.liveActivity.gateway === gatewayUrl ? { liveActivity: device.push.liveActivity } : {}),
      grant: result.grant,
      salt,
      gateway: gatewayUrl,
      expiresAt: result.expiresAt,
      registeredAt: now(),
    };
    const previous = device.push;
    gateway.patchDevice(deviceId, { push });
    if (previous && previous.grant !== push.grant) void delivery.revokeGrant(device, previous);
    syncQuotaNeed();
    return { registered: true, kinds: push.kinds, expiresAt: push.expiresAt };
  }

  function setPrefs(deviceId: string, params: SetPrefsParams) {
    const gateway = options.gateway();
    const device = gateway?.listDevices().find((item) => item.id === deviceId);
    if (!gateway || !device) throw failure("NOT_PAIRED", "this phone is not paired");
    if (!device.push) return { ok: true, registered: false };
    const next: PushRegistration = {
      ...device.push,
      ...(params.kinds !== undefined ? { kinds: params.kinds } : {}),
      ...(params.mutedSessions !== undefined ? { mutedSessions: params.mutedSessions } : {}),
      ...(params.prefsVersion !== undefined ? { prefsVersion: params.prefsVersion } : {}),
      ...(params.live !== undefined ? { live: params.live } : {}),
    };
    gateway.patchDevice(deviceId, { push: next });
    if (params.live?.enabled === false) live.drop(deviceId);
    syncQuotaNeed();
    return { ok: true, registered: true, kinds: next.kinds, mutedSessions: next.mutedSessions ?? [], ...(next.live ? { live: next.live } : {}) };
  }

  const setLiveToken = (deviceId: string, params: LiveTokenParams) => live.setToken(deviceId, params);

  function unregister(deviceId: string) {
    const gateway = options.gateway();
    const device = gateway?.listDevices().find((item) => item.id === deviceId);
    if (gateway && device?.push) {
      void delivery.revokeGrant(device, device.push);
      if (device.push.liveActivity) void delivery.revokeLiveGrant(device, device.push.liveActivity);
      gateway.patchDevice(deviceId, { push: undefined });
    }
    live.drop(deviceId);
    syncQuotaNeed();
    return { registered: false };
  }

  function status(deviceId: string) {
    const gatewayUrl = delivery.url();
    const push = activeRegistration(devices().find((item) => item.id === deviceId)?.push, gatewayUrl, now());
    const mutedCount = push?.mutedSessions?.length ?? 0;
    return {
      gateway: Boolean(gatewayUrl),
      registered: Boolean(push),
      ...(push ? { kinds: push.kinds, expiresAt: push.expiresAt, ...(mutedCount > 0 ? { mutedCount } : {}), ...(push.live ? { live: push.live } : {}) } : {}),
      ...(live.isRelayUnsupported(deviceId) ? { liveRelayUnsupported: true } : {}),
    };
  }

  return {
    register,
    setPrefs,
    setLiveToken,
    unregister,
    status,
    approvalArrived,
    approvalClosed,
    agentsChanged,
    quotaAlert,
    backfill,
    wantsQuota,
    forget: (device: PairedDevice | undefined) => {
      if (device) live.drop(device.id);
      syncQuotaNeed();
      const jobs = [device?.push ? delivery.revokeGrant(device, device.push) : null, device?.push?.liveActivity ? delivery.revokeLiveGrant(device, device.push.liveActivity) : null].filter(Boolean) as Promise<void>[];
      return Promise.all(jobs).then(() => undefined);
    },
    registered: () => devices().filter((device) => activeRegistration(device.push, delivery.url(), now())).length,
    stop() {
      live.stop();
      delivery.stop();
      coalescer.clear();
      approvals.clear();
      baseline = null;
      lastSessions = [];
      if (quotaNeeded !== false) {
        quotaNeeded = false;
        options.onNeedsQuota?.(false);
      }
    },
  };
}

export type PushNotifier = ReturnType<typeof createPushNotifier>;
