import { DesktopGateway, encodePairing, type DeviceStatus, type Identity, type OutdatedPairRequest, type PairedDevice, type PairRequest, type RelayStatus } from "../../../../../packages/mobile-client/src/index.mjs";
import { localEndpoints, startAnnouncer, startDirectServer, wakeTargets, type Announcer } from "../../../../../packages/mobile-client/src/node/index.mjs";
import { createUsageMonitor, readUsageForPhone, type QuotaAlertEvent } from "./agentUsage.ts";
import { createAttendance } from "./attendance.ts";
import { applyKeepAwake, retryKeepAwakeOnGrants } from "./keepAwakeBridge.ts";
import { createHandlers, forwardEvents, TranscriptFanout, type BridgeServices } from "./handlers.ts";
import { relayActive, relayUrlOf, type BridgeConfig } from "./model.ts";
import { createDeviceIdentityTracker, forgetNewSessionDevice } from "./newSession.ts";
import { pushHandlers } from "./pushHandlers.ts";
import { createPushNotifier } from "./pushNotifier.ts";
import type { Schedule } from "./pushQueue.ts";
import { createRelayPool, type RelayPool } from "./relayPool.ts";
import type { RoomController } from "./roomState.ts";
import type { SessionAttachmentStore } from "./sessionAttachments.ts";
import type { SurfaceHub } from "./surfaces.ts";
import { unpairHandlers } from "./unpairHandler.ts";
import type { BridgeVersions } from "./versionInfo.ts";

export interface RuntimeOptions {
  identity: Identity;
  desktopId: string;
  rooms: RoomController;
  devices: PairedDevice[];
  config: () => BridgeConfig;
  desktopName: () => string;
  versions?: BridgeVersions;
  accessCode: string | null;
  services: BridgeServices;
  hub: SurfaceHub;
  attachments?: SessionAttachmentStore;
  schedule: Schedule;
  fetchImpl?: typeof fetch;
  host?: string;
  saveDevices(devices: PairedDevice[]): void;
  askToPair(request: PairRequest): Promise<boolean>;
  outdatedPairRequest?(request: OutdatedPairRequest): void;
  changed(): void;
  warn?(message: string): void;
}

export interface Runtime {
  readonly gateway: DesktopGateway;
  readonly port: number | null;
  relay(): RelayStatus | null;
  endpoints(): { lan: string[]; tailscale: string[] };
  devices(): DeviceStatus[];
  pairingCode(): Promise<{ code: string; expiresAt: number }>;
  cancelPairing(): void;
  revoke(deviceId: string): Promise<boolean>;
  discovering(): boolean;
  rename(): void;
  syncKeepAwake(): void;
  pushRegistered(): number;
  keepAwakeBlocked(): boolean;
  onQuotaAlert(listener: (event: QuotaAlertEvent) => void): () => void;
  stop(): Promise<void>;
}

export class BridgeStartError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

export async function startRuntime(options: RuntimeOptions): Promise<Runtime> {
  const { services, config, hub } = options;
  const fanout = new TranscriptFanout(services);
  let relayStatus: RelayStatus | null = null;
  let relayPool: RelayPool | null = null;
  let awake = false;
  let keepAwakeBlocked = false;
  let port: number | null = null;
  let stopped = false;

  const endpoints = () => (port === null ? { lan: [], tailscale: [] } : localEndpoints(port));
  const start = config();
  const relayEndpointFor = (room: string) =>
    relayActive(start)
      ? { url: relayUrlOf(start), room, ...(options.accessCode && start.relayMode !== "hosted" ? { accessCode: options.accessCode } : {}) }
      : null;
  const activeRelayEndpoint = () => relayEndpointFor(options.rooms.active().room);

  const syncKeepAwake = () => {
    if (stopped) return;
    const want = config().keepAwake && gateway.activeSessions().length > 0;
    if (!want && keepAwakeBlocked) {
      keepAwakeBlocked = false;
      options.changed();
    }
    if (want === awake) return;
    awake = want;
    void applyKeepAwake(services.system, want, (value) => {
      if (stopped || value === keepAwakeBlocked) return;
      keepAwakeBlocked = value;
      options.changed();
    }).then((ok) => {
      if (stopped) {
        if (want && ok) void services.system.setKeepAwake({ active: false }).catch(() => undefined);
        return;
      }
      if (!ok) awake = !want;
    });
  };

  let current: DesktopGateway | null = null;
  let offQuotaPush: (() => void) | null = null;
  let offActivityPush: (() => void) | null = null;
  let usageMonitorRef: ReturnType<typeof createUsageMonitor> | null = null;
  const syncQuotaPush = (needed: boolean) => {
    if (needed) {
      if (!offQuotaPush && usageMonitorRef) {
        offQuotaPush = usageMonitorRef.onQuotaAlert((event) => void notifier.quotaAlert(event));
      }
    } else if (offQuotaPush) {
      const off = offQuotaPush;
      offQuotaPush = null;
      off();
    }
  };
  const syncActivityPush = (needed: boolean) => {
    if (needed) {
      if (!offActivityPush) {
        try {
          offActivityPush = services.agents.on("activity", () => void notifier.agentsChanged());
        } catch {
          offActivityPush = null;
        }
      }
    } else if (offActivityPush) {
      const off = offActivityPush;
      offActivityPush = null;
      off();
    }
  };
  const notifier = createPushNotifier({
    gateway: () => current,
    identity: options.identity,
    desktopId: options.desktopId,
    room: () => options.rooms.active().room,
    desktopName: options.desktopName,
    config,
    accessCode: () => options.accessCode,
    sessions: () => services.agents.sessions(),
    pending: async () => ((await services.approvals.list())?.approvals ?? []).map((item) => item.id),
    schedule: options.schedule,
    onNeedsQuota: syncQuotaPush,
    onNeedsActivity: syncActivityPush,
    fetchImpl: options.fetchImpl,
  });

  const rotateAfterUnpair = async () => {
    await options.rooms.rotate(gateway.listDevices().map((device) => device.id), () => gateway.sessionSeq);
    relayPool?.sync();
  };

  const attendance = createAttendance((params) => services.approvals.attend(params), () => gateway.activeSessions().length);
  const usageMonitor = createUsageMonitor({
    read: () => readUsageForPhone(services.agents),
    emitUsageChanged: (data) => void current?.emit("agents.usageChanged", data),
    emitQuotaAlert: (event) => void current?.emit("agents.quotaAlert", event),
    active: () => (current?.activeSessions().length ?? 0) > 0,
    schedule: options.schedule,
  });
  usageMonitorRef = usageMonitor;

  const identityTracker = createDeviceIdentityTracker(options.devices, (deviceId) => {
    void forgetNewSessionDevice(services.control, deviceId, options.warn);
  });

  const gateway: DesktopGateway = new DesktopGateway({
    identity: options.identity,
    desktop: { id: options.desktopId, name: options.desktopName() },
    devices: options.devices,
    handlers: createHandlers(services, fanout, config, options.desktopName, {
      ...hub.handlers(),
      ...pushHandlers(notifier),
      ...unpairHandlers(notifier, rotateAfterUnpair, (deviceId) => forgetNewSessionDevice(services.control, deviceId, options.warn)),
    }, options.versions, options.attachments, (answer) => usageMonitor.observe(answer)),
    welcome: () => {
      const wake = wakeTargets();
      return { endpoints: { ...endpoints(), relay: activeRelayEndpoint() }, ...(wake.length > 0 ? { wake } : {}) };
    },
    onDevicesChanged: (list) => {
      options.saveDevices(list);
      identityTracker.update(list);
    },
    onPairRequest: start.lan && start.discoverable ? (request) => options.askToPair(request) : null,
    onOutdatedPairRequest: start.lan && start.discoverable ? (request) => options.outdatedPairRequest?.(request) : null,
    onSessionsChanged: () => {
      if (stopped) return;
      const sessions = gateway.activeSessions();
      if (relayPool) relayPool.onSessionsChanged(sessions);
      else options.rooms.confirm(sessions);
      void notifier.backfill();
      notifier.liveResync();
      syncKeepAwake();
      void attendance.sync();
      usageMonitor.sync();
      const active = new Set(sessions.map((session) => session.deviceId));
      void fanout.keepOnly(active);
      hub.keepOnly(active);
      options.changed();
    },
  });

  current = gateway;
  if (notifier.wantsQuota()) syncQuotaPush(true);
  if (notifier.wantsActivity()) syncActivityPush(true);

  let server: ReturnType<typeof startDirectServer> | null = null;
  if (config().lan) {
    server = startDirectServer({ gateway, desktopId: options.desktopId, host: options.host ?? "0.0.0.0", port: config().port });
    try {
      port = await server.ready;
    } catch (error) {
      stopped = true;
      syncQuotaPush(false);
      syncActivityPush(false);
      notifier.stop();
      usageMonitor.stop();
      await server.close();
      const code = (error as { code?: string })?.code === "EADDRINUSE" ? "PORT_IN_USE" : "LISTEN_FAILED";
      throw new BridgeStartError(code, (error as Error)?.message ?? String(error));
    }
  }

  let announcer: Announcer | null = null;
  if (port !== null && config().discoverable) {
    const candidate = startAnnouncer({ desktopId: options.desktopId, name: options.desktopName(), publicKey: options.identity.publicKey, port });
    try {
      await candidate.ready;
      announcer = candidate;
    } catch (error) {
      options.warn?.(`LAN discovery is off: could not announce on mDNS (${(error as Error)?.message ?? String(error)})`);
      await candidate.close().catch(() => undefined);
    }
  }

  relayPool = relayActive(start)
    ? createRelayPool({
        gateway,
        rooms: options.rooms,
        url: relayUrlOf(start),
        desktopId: options.desktopId,
        officialMode: start.relayMode === "hosted",
        accessCode: start.relayMode === "hosted" ? undefined : (options.accessCode ?? undefined),
        schedule: options.schedule,
        onStatus: (status) => {
          if (stopped) return;
          relayStatus = status;
          options.changed();
        },
      })
    : null;

  const offs = [
    ...forwardEvents(services, gateway, fanout),
    services.agents.on("changed", () => void attendance.repeat()),
    services.approvals.on("arrived", (data) => void notifier.approvalArrived(data)),
    services.approvals.on("closed", (data) => void notifier.approvalClosed(data)),
    services.agents.on("changed", () => void notifier.agentsChanged()),
    services.agents.on("changed", () => usageMonitor.nudge()),
    retryKeepAwakeOnGrants(services.system, () => keepAwakeBlocked, () => {
      awake = false;
      syncKeepAwake();
    }),
  ];
  hub.gateway = gateway;

  return {
    gateway,
    port,
    relay: () => relayStatus,
    endpoints,
    devices: () => gateway.listDevices(),
    async pairingCode() {
      const direct = endpoints();
      const hasRelay = relayActive(start);
      if (!direct.lan.length && !direct.tailscale.length && !hasRelay) {
        throw new BridgeStartError("NO_ADDRESS", "no LAN, Tailscale or relay address to pair over");
      }
      const pairingRoom = relayPool ? await relayPool.openPairingRoom() : null;
      const relayed = pairingRoom ? relayEndpointFor(pairingRoom) : null;
      const { token, expiresAt } = gateway.createPairingToken();
      const code = encodePairing({
        desktop: { id: options.desktopId, publicKey: options.identity.publicKey, name: options.desktopName() },
        endpoints: { ...direct, relay: relayed },
        token,
        expiresAt,
      });
      return { code, expiresAt };
    },
    cancelPairing() {
      gateway.cancelPairing();
      relayPool?.closePairingRoom();
    },
    async revoke(deviceId) {
      void notifier.forget(gateway.listDevices().find((device) => device.id === deviceId));
      const existed = gateway.revoke(deviceId);
      await forgetNewSessionDevice(services.control, deviceId, options.warn);
      syncQuotaPush(notifier.wantsQuota());
      syncActivityPush(notifier.wantsActivity());
      if (existed) await rotateAfterUnpair();
      return existed;
    },
    discovering: () => announcer !== null,
    rename: () => announcer?.rename(options.desktopName()),
    syncKeepAwake,
    pushRegistered: () => notifier.registered(),
    keepAwakeBlocked: () => keepAwakeBlocked,
    onQuotaAlert: (listener) => usageMonitor.onQuotaAlert(listener),
    async stop() {
      stopped = true;
      gateway.cancelPairing();
      syncQuotaPush(false);
      syncActivityPush(false);
      notifier.stop();
      usageMonitor.stop();
      if (hub.gateway === gateway) hub.gateway = null;
      hub.keepOnly(new Set());
      await Promise.all(offs.map((off) => Promise.resolve(off()).catch(() => undefined)));
      relayPool?.stop();
      await announcer?.close().catch(() => undefined);
      await server?.close();
      await attendance.stop();
      await fanout.clear();
      if (awake) {
        awake = false;
        await services.system.setKeepAwake({ active: false }).catch(() => undefined);
      }
    },
  };
}
