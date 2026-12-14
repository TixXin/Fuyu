import { connectDesktopRelay, DesktopGateway, encodePairing, type DeviceStatus, type Identity, type PairedDevice, type PairRequest, type RelayStatus } from "../../../../../packages/mobile-client/src/index.mjs";
import { localEndpoints, startAnnouncer, startDirectServer, type Announcer } from "../../../../../packages/mobile-client/src/node/index.mjs";
import { createAttendance } from "./attendance.ts";
import { createHandlers, forwardEvents, TranscriptFanout, type BridgeServices } from "./handlers.ts";
import { relayActive, relayUrlOf, type BridgeConfig } from "./model.ts";
import { pushHandlers } from "./pushHandlers.ts";
import { createPushNotifier } from "./pushNotifier.ts";
import type { Schedule } from "./pushQueue.ts";
import type { SurfaceHub } from "./surfaces.ts";
import { unpairHandlers } from "./unpairHandler.ts";

export interface RuntimeOptions {
  identity: Identity;
  desktopId: string;
  room: string;
  devices: PairedDevice[];
  config: () => BridgeConfig;
  desktopName: () => string;
  accessCode: string | null;
  services: BridgeServices;
  hub: SurfaceHub;
  schedule: Schedule;
  fetchImpl?: typeof fetch;
  host?: string;
  saveDevices(devices: PairedDevice[]): void;
  askToPair(request: PairRequest): Promise<boolean>;
  changed(): void;
  warn?(message: string): void;
}

export interface Runtime {
  readonly gateway: DesktopGateway;
  readonly port: number | null;
  relay(): RelayStatus | null;
  endpoints(): { lan: string[]; tailscale: string[] };
  devices(): DeviceStatus[];
  pairingCode(): { code: string; expiresAt: number };
  revoke(deviceId: string): boolean;
  discovering(): boolean;
  rename(): void;
  syncKeepAwake(): void;
  pushRegistered(): number;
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
  let awake = false;
  let port: number | null = null;

  const endpoints = () => (port === null ? { lan: [], tailscale: [] } : localEndpoints(port));
  const start = config();
  const relayEndpoint = () => (relayActive(start) ? { url: relayUrlOf(start), room: options.room, ...(options.accessCode && start.relayMode !== "hosted" ? { accessCode: options.accessCode } : {}) } : null);

  const syncKeepAwake = () => {
    const want = config().keepAwake && gateway.activeSessions().length > 0;
    if (want === awake) return;
    awake = want;
    services.system.setKeepAwake({ active: want }).catch(() => {
      awake = !want;
    });
  };

  let current: DesktopGateway | null = null;
  const notifier = createPushNotifier({
    gateway: () => current,
    identity: options.identity,
    desktopId: options.desktopId,
    room: options.room,
    desktopName: options.desktopName,
    config,
    accessCode: () => options.accessCode,
    sessions: () => services.agents.sessions(),
    pending: async () => ((await services.approvals.list())?.approvals ?? []).map((item) => item.id),
    schedule: options.schedule,
    fetchImpl: options.fetchImpl,
  });

  const attendance = createAttendance((params) => services.approvals.attend(params), () => gateway.activeSessions().length);

  const gateway: DesktopGateway = new DesktopGateway({
    identity: options.identity,
    desktop: { id: options.desktopId, name: options.desktopName() },
    devices: options.devices,
    handlers: createHandlers(services, fanout, config, options.desktopName, { ...hub.handlers(), ...pushHandlers(notifier), ...unpairHandlers(notifier) }),
    welcome: () => ({ endpoints: { ...endpoints(), relay: relayEndpoint() } }),
    onDevicesChanged: (list) => options.saveDevices(list),
    onPairRequest: (request) => (config().lan && config().discoverable ? options.askToPair(request) : false),
    onSessionsChanged: () => {
      void notifier.backfill();
      syncKeepAwake();
      void attendance.sync();
      const active = new Set(gateway.activeSessions().map((session) => session.deviceId));
      void fanout.keepOnly(active);
      hub.keepOnly(active);
      options.changed();
    },
  });

  current = gateway;

  let server: ReturnType<typeof startDirectServer> | null = null;
  if (config().lan) {
    server = startDirectServer({ gateway, desktopId: options.desktopId, host: options.host ?? "0.0.0.0", port: config().port });
    try {
      port = await server.ready;
    } catch (error) {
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

  const relay = relayActive(start)
    ? connectDesktopRelay({
        gateway,
        url: relayUrlOf(start),
        room: options.room,
        desktopId: options.desktopId,
        accessCode: start.relayMode === "hosted" ? undefined : (options.accessCode ?? undefined),
        onStatus: (status) => {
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
  ];
  hub.gateway = gateway;

  return {
    gateway,
    port,
    relay: () => relayStatus,
    endpoints,
    devices: () => gateway.listDevices(),
    pairingCode() {
      const direct = endpoints();
      const relayed = relayEndpoint();
      if (!direct.lan.length && !direct.tailscale.length && !relayed) throw new BridgeStartError("NO_ADDRESS", "no LAN, Tailscale or relay address to pair over");
      const { token, expiresAt } = gateway.createPairingToken();
      const code = encodePairing({
        desktop: { id: options.desktopId, publicKey: options.identity.publicKey, name: options.desktopName() },
        endpoints: { ...direct, relay: relayed },
        token,
        expiresAt,
      });
      return { code, expiresAt };
    },
    revoke: (deviceId) => {
      void notifier.forget(gateway.listDevices().find((device) => device.id === deviceId));
      return gateway.revoke(deviceId);
    },
    discovering: () => announcer !== null,
    rename: () => announcer?.rename(options.desktopName()),
    syncKeepAwake,
    pushRegistered: () => notifier.registered(),
    async stop() {
      gateway.cancelPairing();
      notifier.stop();
      if (hub.gateway === gateway) hub.gateway = null;
      hub.keepOnly(new Set());
      await Promise.all(offs.map((off) => Promise.resolve(off()).catch(() => undefined)));
      relay?.close();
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
