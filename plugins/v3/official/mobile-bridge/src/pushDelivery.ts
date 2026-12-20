import {
  createPushGatewayClient,
  derivePushKey,
  deriveWakeKey,
  fromBase64Url,
  pushRoomTag,
  randomBytes,
  sealLivePush,
  sealPush,
  toBase64Url,
  type Identity,
  type LiveActivityRegistration,
  type LivePushPayload,
  type LiveWakeMeta,
  type PairedDevice,
  type PushGrantPurpose,
  type PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { pushGatewayOf, relayActive, relayUrlOf, type BridgeConfig } from "./model.ts";
import { createPushQueue, type Schedule } from "./pushQueue.ts";
import { activeRegistration } from "./pushRecord.ts";
import type { Notice } from "./pushText.ts";

export const PUSH_TTL_SECONDS = 3600;
const DEADLINE_MS = 5 * 60_000;

function sameHost(gatewayUrl: string, config: BridgeConfig): boolean {
  if (!relayActive(config)) return false;
  try {
    return new URL(gatewayUrl).host === new URL(relayUrlOf(config)).host;
  } catch {
    return false;
  }
}

export function createPushDelivery(options: {
  identity: Identity;
  desktopId: string;
  config(): BridgeConfig;
  accessCode(): string | null;
  schedule: Schedule;
  now: () => number;
  fetchImpl?: typeof fetch;
  onGone: (deviceId: string) => void;
}) {
  const keys = new Map<string, Promise<Uint8Array>>();
  const newId = () => toBase64Url(randomBytes(12));
  const url = () => pushGatewayOf(options.config());
  const queue = createPushQueue({ schedule: options.schedule, now: options.now, onGone: options.onGone });

  function clientFor(gatewayUrl: string) {
    const config = options.config();
    return createPushGatewayClient({
      url: gatewayUrl,
      accessCode: config.relayMode !== "hosted" && sameHost(gatewayUrl, config) ? options.accessCode() : null,
      fetchImpl: options.fetchImpl,
      now: options.now,
    });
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
  const wakeKeyForSalt = (device: PairedDevice, salt: string) => cached(`w|${device.id}|${device.publicKey}|${salt}`, () => deriveWakeKey(options.identity.keys.privateKey, device.publicKey, fromBase64Url(salt)));
  const wakeKey = (device: PairedDevice, push: PushRegistration) => wakeKeyForSalt(device, push.salt);

  async function grant(device: PairedDevice, gatewayUrl: string, params: { platform: "apns" | "fcm"; token: string; environment: "production" | "sandbox"; language: "zh" | "en"; room: string; purpose?: PushGrantPurpose }) {
    const salt = randomBytes(16);
    const key = await deriveWakeKey(options.identity.keys.privateKey, device.publicKey, salt);
    const result = await clientFor(gatewayUrl).grant({
      platform: params.platform,
      token: params.token,
      environment: params.environment,
      language: params.language,
      wakeKey: key,
      room: await pushRoomTag(params.room),
      ...(params.purpose ? { purpose: params.purpose } : {}),
    });
    return { salt: toBase64Url(salt), result };
  }

  async function deliver(device: PairedDevice, notice: Notice, wake: { kind: "alert" | "update"; collapseId?: string; id?: string; closes?: string }): Promise<boolean> {
    const push = activeRegistration(device.push, url(), options.now());
    if (!push) return false;
    const payload = { id: wake.id ?? newId(), ts: options.now(), kind: notice.kind, title: notice.title, body: notice.body, ...(notice.open ? { open: notice.open } : {}), ...(wake.closes ? { closes: wake.closes } : {}) };
    let envelope;
    try {
      envelope = await sealPush({ key: await pushKey(device), desktopId: options.desktopId, deviceId: device.id, payload });
    } catch {
      return false;
    }
    const key = await wakeKey(device, push);
    const client = clientFor(push.gateway);
    void queue.add({
      deviceId: device.id,
      deadline: options.now() + DEADLINE_MS,
      send: () => client.wake({ grant: push.grant, wakeKey: key, kind: wake.kind, envelope, ttlSeconds: PUSH_TTL_SECONDS, ...(wake.collapseId ? { collapseId: wake.collapseId } : {}) }),
    });
    return true;
  }

  async function deliverLiveApns(device: PairedDevice, payload: LivePushPayload, meta: LiveWakeMeta): Promise<{ status: "ok" } | { status: "relay-unsupported" } | { status: "rate-limited"; retryAfterSeconds?: number } | { status: "failed" }> {
    const push = activeRegistration(device.push, url(), options.now());
    const liveReg = push?.liveActivity;
    if (!push || !liveReg || liveReg.gateway !== push.gateway || liveReg.expiresAt <= options.now()) return { status: "failed" };
    let envelope;
    try {
      envelope = await sealLivePush({ key: await pushKey(device), desktopId: options.desktopId, deviceId: device.id, payload });
    } catch {
      return { status: "failed" };
    }
    const key = await wakeKeyForSalt(device, liveReg.salt);
    const kind = meta.event === "end" ? "la-end" : "la-update";
    const result = await clientFor(liveReg.gateway).wake({ grant: liveReg.grant, wakeKey: key, kind, envelope, ttlSeconds: PUSH_TTL_SECONDS, live: meta });
    if (result.ok) return { status: "ok" };
    if (result.status === 429) return { status: "rate-limited", retryAfterSeconds: result.retryAfter ?? undefined };
    if (result.status === 400 && (result.code === "INVALID_BODY" || result.code === "UNEXPECTED_FIELD" || result.code === "INVALID_PURPOSE")) {
      return { status: "relay-unsupported" };
    }
    return { status: "failed" };
  }

  async function deliverLiveFcm(device: PairedDevice, payload: LivePushPayload): Promise<{ status: "ok" } | { status: "relay-unsupported" } | { status: "rate-limited"; retryAfterSeconds?: number } | { status: "failed" }> {
    const push = activeRegistration(device.push, url(), options.now());
    if (!push) return { status: "failed" };
    let envelope;
    try {
      envelope = await sealLivePush({ key: await pushKey(device), desktopId: options.desktopId, deviceId: device.id, payload });
    } catch {
      return { status: "failed" };
    }
    const key = await wakeKey(device, push);
    const result = await clientFor(push.gateway).wake({ grant: push.grant, wakeKey: key, kind: "live", envelope, ttlSeconds: PUSH_TTL_SECONDS });
    if (result.ok) return { status: "ok" };
    if (result.status === 429) return { status: "rate-limited", retryAfterSeconds: result.retryAfter ?? undefined };
    if (result.status === 400 && (result.code === "INVALID_BODY" || result.code === "UNEXPECTED_FIELD")) {
      return { status: "relay-unsupported" };
    }
    return { status: "failed" };
  }

  async function revokeGrant(device: PairedDevice, push: PushRegistration): Promise<void> {
    try {
      await clientFor(push.gateway).revoke({ grant: push.grant, wakeKey: await wakeKey(device, push) });
    } catch {
      return;
    }
  }

  async function revokeLiveGrant(device: PairedDevice, liveReg: LiveActivityRegistration): Promise<void> {
    try {
      await clientFor(liveReg.gateway).revoke({ grant: liveReg.grant, wakeKey: await wakeKeyForSalt(device, liveReg.salt) });
    } catch {
      return;
    }
  }

  return {
    newId,
    url,
    grant,
    deliver,
    deliverLiveApns,
    deliverLiveFcm,
    revokeGrant,
    revokeLiveGrant,
    stop() {
      queue.stop();
      keys.clear();
    },
  };
}
