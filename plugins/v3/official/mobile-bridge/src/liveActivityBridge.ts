import type {
  PairedDevice,
  PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { createLiveActivityController, isLiveEnabledFor, type LiveDeliveryDeps } from "./liveActivity.ts";
import { FOREGROUND } from "./pushPrefs.ts";
import type { Schedule } from "./pushQueue.ts";

export interface LiveGrantResult {
  salt: string;
  result: {
    ok: boolean;
    status: number;
    code?: string;
    retryable?: boolean;
    grant?: string;
    expiresAt?: number;
  };
}

export async function applyLiveToken(options: {
  device: PairedDevice;
  gatewayUrl: string | null;
  room: string;
  now: number;
  params: { activityId: string; token: string; environment: "production" | "sandbox"; frequentPushes?: boolean };
  patch: (push: PushRegistration) => void;
  grant: (params: {
    platform: "apns";
    token: string;
    environment: "production" | "sandbox";
    language: "zh" | "en";
    room: string;
    purpose: "la";
  }) => Promise<LiveGrantResult>;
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
  gateway: () => {
    listDevices(): PairedDevice[];
    activeSessions(): { deviceId: string; data: Map<string, unknown> }[];
    patchDevice(id: string, patch: Partial<PairedDevice>): PairedDevice | null;
  } | null;
  room: string | (() => string);
  desktopName: () => string;
  schedule: Schedule;
  now: () => number;
  delivery: {
    url: () => string | null;
    newId: () => string;
    grant: (
      device: PairedDevice,
      gatewayUrl: string,
      params: { platform: "apns"; token: string; environment: "production" | "sandbox"; language: "zh" | "en"; room: string; purpose: "la" },
    ) => Promise<LiveGrantResult>;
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
    isDeviceConnected: (deviceId) => (options.gateway()?.activeSessions() ?? []).some((session) => session.deviceId === deviceId && session.data.get(FOREGROUND) !== false),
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
