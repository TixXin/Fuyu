import {
  createPushGatewayClient,
  derivePushKey,
  deriveWakeKey,
  fromBase64Url,
  pushRoomTag,
  randomBytes,
  sealPush,
  toBase64Url,
  type DesktopGateway,
  type GatewaySession,
  type Identity,
  type PairedDevice,
  type PushKind,
  type PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { pushGatewayOf, relayActive, relayUrlOf, type BridgeConfig } from "./model.ts";
import { activeRegistration, type RegisterParams } from "./pushRecord.ts";
import { createPushQueue, type Schedule } from "./pushQueue.ts";
import { approvalNotice, closedNotice, sessionNotice, type Notice } from "./pushText.ts";

export const FOREGROUND = "pushForeground";
export const PUSH_TTL_SECONDS = 3600;
const DEADLINE_MS = 5 * 60_000;
const MAX_APPROVALS = 200;

interface ApprovalItem { id: number; kind?: string; agent?: string; sessionId?: string; toolName?: string; toolInput?: unknown; questions?: unknown }
interface ApprovalEvent { approval?: ApprovalItem }
interface ApprovalEntry { approval: { id: number; kind: string; agent: string; sessionId: string; toolName: string; toolInput: unknown; questions?: unknown }; pushId: string; collapseId: string; devices: Set<string> }
interface ClosedEvent { id?: number; decision?: string }
interface SessionEntry { key: string; provider: string; sessionId: string; title: string | null; light: string; lastReply?: string }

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
  fetchImpl?: typeof fetch;
}

function failure(code: string, message: string): Error {
  return Object.assign(new Error(message), { code });
}

function sameHost(gatewayUrl: string, config: BridgeConfig): boolean {
  if (!relayActive(config)) return false;
  try {
    return new URL(gatewayUrl).host === new URL(relayUrlOf(config)).host;
  } catch {
    return false;
  }
}

export function transition(before: string, after: string): "attention" | "done" | "error" | null {
  if (before === "working" && after === "done") return "done";
  if (before === "working" && after === "yourTurn") return "attention";
  if (after === "failed" && before !== "failed") return "error";
  return null;
}

export function isAway(sessions: GatewaySession[], deviceId: string): boolean {
  const live = sessions.filter((session) => session.deviceId === deviceId);
  return live.length === 0 || live.every((session) => session.data.get(FOREGROUND) === false);
}

export function createPushNotifier(options: NotifierOptions) {
  const now = options.now ?? (() => Date.now());
  const approvals = new Map<number, ApprovalEntry>();
  const keys = new Map<string, Promise<Uint8Array>>();
  let baseline: Map<string, string> | null = null;
  let busy = false;
  let dirty = false;
  let backfilling = false;
  let backfillAgain = false;

  const newId = () => toBase64Url(randomBytes(12));
  const url = () => pushGatewayOf(options.config());
  const devices = () => options.gateway()?.listDevices() ?? [];

  const queue = createPushQueue({
    schedule: options.schedule,
    now,
    onGone: (deviceId) => void options.gateway()?.patchDevice(deviceId, { push: undefined }),
  });

  function clientFor(gatewayUrl: string) {
    const config = options.config();
    return createPushGatewayClient({ url: gatewayUrl, accessCode: config.relayMode !== "hosted" && sameHost(gatewayUrl, config) ? options.accessCode() : null, fetchImpl: options.fetchImpl, now });
  }

  function cached(key: string, make: () => Promise<Uint8Array>): Promise<Uint8Array> {
    let value = keys.get(key);
    if (!value) {
      value = make();
      keys.set(key, value);
      if (keys.size > 64) keys.delete(keys.keys().next().value as string);
    }
    return value;
  }

  const pushKey = (device: PairedDevice) => cached(`p|${device.id}|${device.publicKey}`, () => derivePushKey(options.identity.keys.privateKey, device.publicKey));
  const wakeKey = (device: PairedDevice, push: PushRegistration) => cached(`w|${device.id}|${device.publicKey}|${push.salt}`, () => deriveWakeKey(options.identity.keys.privateKey, device.publicKey, fromBase64Url(push.salt)));

  function recipients(kind: PushKind): PairedDevice[] {
    const gateway = options.gateway();
    if (!gateway || !url()) return [];
    const live = gateway.activeSessions();
    return gateway.listDevices().filter((device) => activeRegistration(device.push, url(), now())?.kinds.includes(kind) && isAway(live, device.id));
  }

  async function deliver(device: PairedDevice, notice: Notice, wake: { kind: "alert" | "update"; collapseId?: string; id?: string; closes?: string }): Promise<boolean> {
    const push = activeRegistration(device.push, url(), now());
    if (!push) return false;
    const payload = { id: wake.id ?? newId(), ts: now(), kind: notice.kind, title: notice.title, body: notice.body, ...(notice.open ? { open: notice.open } : {}), ...(wake.closes ? { closes: wake.closes } : {}) };
    let envelope;
    try {
      envelope = await sealPush({ key: await pushKey(device), desktopId: options.desktopId, deviceId: device.id, payload });
    } catch {
      return false;
    }
    const key = await wakeKey(device, push);
    const client = clientFor(push.gateway);
    void queue.add({ deviceId: device.id, deadline: now() + DEADLINE_MS, send: () => client.wake({ grant: push.grant, wakeKey: key, kind: wake.kind, envelope, ttlSeconds: PUSH_TTL_SECONDS, ...(wake.collapseId ? { collapseId: wake.collapseId } : {}) }) });
    return true;
  }

  async function revokeGrant(device: PairedDevice, push: PushRegistration): Promise<void> {
    try {
      await clientFor(push.gateway).revoke({ grant: push.grant, wakeKey: await wakeKey(device, push) });
    } catch {
      return;
    }
  }

  async function approvalArrived(event: ApprovalEvent | ApprovalItem | null | undefined): Promise<void> {
    const raw: ApprovalItem | undefined = event && typeof event === "object"
      ? ("approval" in event ? event.approval : "id" in event ? event : undefined)
      : undefined;
    if (!raw || typeof raw.id !== "number") return;
    const approval = { id: raw.id, kind: raw.kind ?? "permission", agent: raw.agent ?? "", sessionId: raw.sessionId ?? "", toolName: raw.toolName ?? "", toolInput: raw.toolInput, ...(raw.questions !== undefined ? { questions: raw.questions } : {}) };
    let entry = approvals.get(approval.id);
    if (!entry) {
      entry = { approval, pushId: newId(), collapseId: newId(), devices: new Set() };
      approvals.set(approval.id, entry);
      if (approvals.size > MAX_APPROVALS) approvals.delete(approvals.keys().next().value as number);
    }
    await sendApproval(entry);
  }

  async function sendApproval(entry: ApprovalEntry): Promise<void> {
    for (const device of recipients("approval")) {
      if (entry.devices.has(device.id)) continue;
      entry.devices.add(device.id);
      const notice = approvalNotice(entry.approval, options.desktopName(), device.push?.language ?? "en");
      if (!(await deliver(device, notice, { kind: "alert", collapseId: entry.collapseId, id: entry.pushId }))) entry.devices.delete(device.id);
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
    if (!entry || entry.devices.size === 0) return;
    const live = options.gateway()?.activeSessions() ?? [];
    for (const device of devices()) {
      if (!entry.devices.has(device.id) || !isAway(live, device.id)) continue;
      await deliver(device, closedNotice(event.decision, device.push?.language ?? "en"), { kind: "update", collapseId: entry.collapseId, closes: entry.pushId });
    }
  }

  function wantsSessions(): boolean {
    return Boolean(url()) && devices().some((device) => {
      const push = activeRegistration(device.push, url(), now());
      return Boolean(push && (push.kinds.includes("done") || push.kinds.includes("error")));
    });
  }

  async function compare(list: SessionEntry[]): Promise<void> {
    const previous = baseline;
    baseline = new Map(list.map((session) => [session.key, session.light]));
    if (!previous) return;
    for (const session of list) {
      const before = previous.get(session.key);
      const kind = before === undefined ? null : transition(before, session.light);
      if (!kind) continue;
      for (const device of recipients(kind === "error" ? "error" : "done")) {
        await deliver(device, sessionNotice(kind, session, options.desktopName(), device.push?.language ?? "en"), { kind: "alert" });
      }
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

  async function register(deviceId: string, params: RegisterParams) {
    const gatewayUrl = url();
    if (!gatewayUrl) return { registered: false, reason: "NO_GATEWAY" };
    const gateway = options.gateway();
    const device = gateway?.listDevices().find((item) => item.id === deviceId);
    if (!gateway || !device) throw failure("NOT_PAIRED", "this phone is not paired");
    const salt = randomBytes(16);
    const key = await deriveWakeKey(options.identity.keys.privateKey, device.publicKey, salt);
    const activeRoom = typeof options.room === "function" ? options.room() : options.room;
    const result = await clientFor(gatewayUrl).grant({ platform: params.platform, token: params.token, environment: params.environment, language: params.language, wakeKey: key, room: await pushRoomTag(activeRoom) });
    if (!result.ok || !result.grant || !result.expiresAt) {
      throw failure(result.retryable ? "GATEWAY_UNAVAILABLE" : "GATEWAY_REJECTED", `push gateway answered ${result.status}${result.code ? ` ${result.code}` : ""}`);
    }
    const push: PushRegistration = { platform: params.platform, environment: params.environment, language: params.language, kinds: params.kinds, grant: result.grant, salt: toBase64Url(salt), gateway: gatewayUrl, expiresAt: result.expiresAt, registeredAt: now() };
    const previous = device.push;
    gateway.patchDevice(deviceId, { push });
    if (previous && previous.grant !== push.grant) void revokeGrant(device, previous);
    return { registered: true, kinds: push.kinds, expiresAt: push.expiresAt };
  }

  function unregister(deviceId: string) {
    const gateway = options.gateway();
    const device = gateway?.listDevices().find((item) => item.id === deviceId);
    if (gateway && device?.push) {
      void revokeGrant(device, device.push);
      gateway.patchDevice(deviceId, { push: undefined });
    }
    return { registered: false };
  }

  function status(deviceId: string) {
    const push = activeRegistration(devices().find((item) => item.id === deviceId)?.push, url(), now());
    return { gateway: Boolean(url()), registered: Boolean(push), ...(push ? { kinds: push.kinds, expiresAt: push.expiresAt } : {}) };
  }

  return {
    register,
    unregister,
    status,
    approvalArrived,
    approvalClosed,
    agentsChanged,
    backfill,
    forget: (device: PairedDevice | undefined) => (device?.push ? revokeGrant(device, device.push) : Promise.resolve()),
    registered: () => devices().filter((device) => activeRegistration(device.push, url(), now())).length,
    stop() {
      queue.stop();
      approvals.clear();
      keys.clear();
      baseline = null;
    },
  };
}

export type PushNotifier = ReturnType<typeof createPushNotifier>;
