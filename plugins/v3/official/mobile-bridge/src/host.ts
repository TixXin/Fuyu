import { hostname } from "node:os";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { defineService } from "@fuyu/plugin-base/services";
import { messagesV1, mobileGrantsV1, secretsV1 } from "@fuyu/plugin-services";
import { fingerprint, PAIRING_TTL_MS, type PairedDevice } from "../../../../../packages/mobile-client/src/index.mjs";
import { clipboardOriginals, clipboardSurface, clipboardUploads, forwardClipboard, type ClipboardClient } from "./clipboardSurface.ts";
import { BookKeeper, startRefusing } from "./bookKeeper.ts";
import { addBuiltinSurfaces } from "./builtinSurfaces.ts";
import { bridgeServices } from "./handlers.ts";
import { METHODS, TOPICS, normalizeConfig, pushGatewayOf, type BridgeConfig, type BridgeState } from "./model.ts";
import { forgetNewSessionDevice } from "./newSession.ts";
import { provideFuyuMobile } from "./mobileService.ts";
import { bindLocale } from "./locale.ts";
import { createPairPrompt, type PairNotices } from "./pairPrompt.ts";
import { ensureRoomController, type RoomController } from "./roomState.ts";
import { startRuntime, type Runtime } from "./runtime.ts";
import { ATTACHMENT_SWEEP_MS, SessionAttachmentStore } from "./sessionAttachments.ts";
import { SurfaceHub, type GrantsClient } from "./surfaces.ts";
import { ensureIdentity, readConfig, SECRET_ACCESS_CODE, writeBook, writeConfig, type DeviceBook, type SecretStore } from "./store.ts";
import { bridgeVersions } from "./versionInfo.ts";
import { waitUpTo } from "./waitUpTo.ts";

const DISPOSE_WAIT_MS = 10_000;

export const name = "@fuyu/mobile-bridge";
export const inject = {
  clients: null,
  activities: { required: false },
  settings: { required: false },
  "messages/v1": { required: false },
  "secrets/v1": null,
  "agents/v1": { required: false },
  "agents.transcript/v1": { required: false },
  "agents.control/v1": { required: false },
  "approvals/v1": { required: false },
  "todos/v1": { required: false },
  "system-context/v1": { required: false },
  "system-control/v1": { required: false },
  "appearance/v1": { required: false },
  "clipboard/v1": { required: false },
  "media/v1": { required: false },
  "timers/v1": { required: false },
  "file-shelf/v1": { required: false },
  "actions/v1": { required: false },
  "mobile-grants/v1": { required: false },
  "computer-control/v1": { required: false },
};

const RESTART_KEYS: (keyof BridgeConfig)[] = ["enabled", "port", "lan", "discoverable", "relayMode", "relayUrl"];
const clipboardExtendedV1 = defineService("clipboard/v1", {
  methods: { history: true, image: true, copyText: true, pasteText: true, copyImage: true, setFavorite: true, remove: true },
  events: { captured: true, changed: true },
});

function errorCode(error: unknown): string {
  const code = (error as { code?: unknown })?.code;
  return typeof code === "string" ? code : "START_FAILED";
}

export function apply(ctx: Context) {
  bindLocale(ctx);
  const services = bridgeServices(ctx);
  const hub = new SurfaceHub(ctx.services.get(mobileGrantsV1) as unknown as GrantsClient);
  const clipboard = ctx.services.get(clipboardExtendedV1) as unknown as ClipboardClient;
  const originals = clipboardOriginals(clipboard);
  const uploads = clipboardUploads(clipboard);
  const attachments = new SessionAttachmentStore(join(ctx.dataDir, "session-attachments"));
  hub.addBuiltin(clipboardSurface(clipboard, originals, uploads));
  const offOriginals = ctx.setInterval(() => {
    originals.sweep();
    uploads.sweep();
    attachments.sweepUploads();
    if (keeper.recover()) void restart();
  }, 15_000);
  const offAttachments = ctx.setInterval(() => {
    attachments.sweep();
  }, ATTACHMENT_SWEEP_MS);
  const offBuiltins = addBuiltinSurfaces(ctx, hub);
  provideFuyuMobile(ctx, hub);
  const secrets = ctx.services.get(secretsV1) as unknown as SecretStore;
  let config = readConfig(ctx.dataDir);
  const warn = (message: string) => console.warn(`[mobile-bridge] ${message}`);
  const keeper = new BookKeeper(ctx.dataDir, (ms) => ctx.sleep(ms), warn);
  let stopRefusing: (() => Promise<void>) | null = null;
  let runtime: Runtime | null = null;
  let error: string | null = null;
  let pairing: { code: string; expiresAt: number } | null = null;
  let stopPairingTimer: (() => Promise<void>) | null = null;
  let print: string | null = null;
  let hasAccessCode = false;
  let chain: Promise<unknown> = Promise.resolve();
  let disposed = false;

  const desktopName = () => config.desktopName || hostname().replace(/\.local$/, "").slice(0, 64) || "Fuyu";

  const snapshot = (): BridgeState => ({
    config,
    running: runtime !== null,
    error,
    port: runtime?.port ?? null,
    endpoints: runtime?.endpoints() ?? { lan: [], tailscale: [] },
    relay: runtime?.relay() ?? null,
    devices: (runtime?.devices() ?? (keeper.book?.devices ?? []).map((device) => ({ ...device, link: null }))).map(
      ({ id, name: label, pairedAt, lastSeenAt, link, pairedName, previousName, renamedAt }) => ({
        id,
        name: label,
        pairedAt,
        lastSeenAt,
        link,
        ...(pairedName ? { pairedName } : {}),
        ...(previousName ? { previousName } : {}),
        ...(typeof renamedAt === "number" ? { renamedAt } : {}),
      }),
    ),
    pairing: pairing && pairing.expiresAt > Date.now() ? pairing : null,
    pairRequest: prompt.view(),
    discovering: runtime?.discovering() ?? false,
    fingerprint: print,
    hasAccessCode,
    push: { gateway: Boolean(pushGatewayOf(config)), registered: runtime?.pushRegistered() ?? 0 },
    keepAwakeBlocked: runtime?.keepAwakeBlocked() ?? false,
    updatedAt: Date.now(),
  });

  const publish = () => {
    if (disposed) return;
    ctx.clients.publish(TOPICS.state, snapshot());
  };
  const prompt = createPairPrompt(ctx, () => publish(), ctx.services.get(messagesV1) as unknown as PairNotices);

  const saveDevices = (book: DeviceBook, devices: PairedDevice[]) => {
    book.devices = devices;
    writeBook(ctx.dataDir, book);
  };

  const loadRooms = (book: DeviceBook): Promise<RoomController> =>
    ensureRoomController({
      secrets,
      book,
      saveBook: () => writeBook(ctx.dataDir, book),
      wait: (ms) => ctx.sleep(ms),
      warn,
    });

  const clearPairing = () => {
    pairing = null;
    if (stopPairingTimer) void stopPairingTimer();
    stopPairingTimer = null;
    runtime?.cancelPairing();
  };

  async function stop() {
    clearPairing();
    const current = runtime;
    runtime = null;
    const refusing = stopRefusing;
    stopRefusing = null;
    await refusing?.();
    if (current) {
      if (keeper.book) keeper.book.devices = current.devices();
      await current.stop();
    }
  }

  async function refuse() {
    if (!config.lan) return;
    const identity = await ensureIdentity(secrets);
    print = await fingerprint(identity.publicKey);
    stopRefusing = await startRefusing({ identity, port: config.port, warn });
  }

  async function start() {
    const book = await keeper.open();
    const [identity, rooms] = await Promise.all([ensureIdentity(secrets), loadRooms(book)]);
    print = await fingerprint(identity.publicKey);
    const accessCode = (await secrets.get({ name: SECRET_ACCESS_CODE }).catch(() => ({ value: null }))).value;
    hasAccessCode = Boolean(accessCode);
    runtime = await startRuntime({
      identity,
      desktopId: book.desktopId,
      rooms,
      devices: book.devices,
      config: () => config,
      desktopName,
      versions: bridgeVersions(),
      accessCode,
      services,
      hub,
      attachments,
      schedule: (fn, ms) => ctx.setTimeout(fn, ms),
      saveDevices: (devices) => saveDevices(book, devices),
      askToPair: (request) => prompt.ask(request),
      outdatedPairRequest: (request) => prompt.outdated(request),
      changed: publish,
      warn,
    });
  }

  const restart = () => {
    chain = chain.then(async () => {
      await stop();
      error = null;
      await keeper.open().catch(() => null);
      if (config.enabled && !disposed) {
        try {
          await start();
          if (disposed) await stop();
        } catch (failure) {
          error = errorCode(failure);
          await stop();
          if (keeper.failure && !disposed) await refuse().catch((reason) => warn(String(reason)));
          if (disposed) await stop();
        }
      }
      publish();
    });
    return chain;
  };

  ctx.clients.handle(METHODS.state, async () => {
    await chain;
    if (!print) {
      const { value } = await secrets.get({ name: SECRET_ACCESS_CODE }).catch(() => ({ value: null }));
      hasAccessCode = Boolean(value);
    }
    return snapshot();
  });

  ctx.clients.handle(METHODS.setConfig, async (patch: unknown) => {
    const before = config;
    config = normalizeConfig(patch, config);
    writeConfig(ctx.dataDir, config);
    if (RESTART_KEYS.some((key) => before[key] !== config[key])) await restart();
    else {
      runtime?.syncKeepAwake();
      if (before.desktopName !== config.desktopName) runtime?.rename();
      publish();
    }
    return snapshot();
  });

  ctx.clients.handle(METHODS.setAccessCode, async (params: { value?: unknown }) => {
    const value = typeof params?.value === "string" ? params.value.trim().slice(0, 256) : "";
    if (value) await secrets.set({ name: SECRET_ACCESS_CODE, value });
    else await secrets.remove({ name: SECRET_ACCESS_CODE });
    hasAccessCode = Boolean(value);
    if (runtime && config.relayMode !== "off") await restart();
    else publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.startPairing, async () => {
    await chain;
    if (!runtime) throw Object.assign(new Error("turn the bridge on first"), { code: (config.enabled && keeper.failure?.code) || "NOT_RUNNING" });
    clearPairing();
    pairing = await runtime.pairingCode();
    stopPairingTimer = ctx.setTimeout(() => {
      pairing = null;
      stopPairingTimer = null;
      runtime?.cancelPairing();
      publish();
    }, PAIRING_TTL_MS);
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.cancelPairing, () => {
    clearPairing();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.answerPairRequest, (params: { allow?: unknown }) => {
    prompt.answer(params?.allow === true);
    return snapshot();
  });

  ctx.clients.handle(METHODS.revoke, async (params: { id?: unknown }) => {
    await chain;
    const id = typeof params?.id === "string" ? params.id : "";
    if (runtime) await runtime.revoke(id);
    else if (keeper.book) {
      const book = keeper.book;
      const before = book.devices.length;
      saveDevices(book, book.devices.filter((device) => device.id !== id));
      await forgetNewSessionDevice(services.control, id, warn);
      if (book.devices.length !== before) {
        const rooms = await loadRooms(book);
        await rooms.rotate(book.devices.map((device) => device.id));
      }
    }
    publish();
    return snapshot();
  });

  const offClipboard = forwardClipboard(clipboard, hub);
  const offGrants = hub.grants?.on("changed", ({ grants }) => hub.setGrants(grants));
  void hub.refreshGrants().catch(() => undefined);

  ctx.effect(() => () => {
    void offClipboard();
    offOriginals();
    offAttachments();
    originals.stop();
    uploads.stop();
    attachments.stop();
    void offBuiltins();
    void offGrants?.();
    disposed = true;
    void waitUpTo(chain, DISPOSE_WAIT_MS).then(() => stop()).catch(() => undefined);
  });

  void restart();
}
