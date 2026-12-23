import { realpathSync } from "node:fs";
import { join, sep } from "node:path";
import { pathToFileURL } from "node:url";
import Loader from "@cordisjs/loader";
import { Context } from "cordis";
import { APP_HOST_EXTENSIONS, connectRemoteForwards } from "../app/host.mjs";
import { HOST_SHARED_MODULES } from "../protocol.mjs";
import { SAVE_AFTER_MS, noteHost } from "./access.mjs";
import { recordAccess } from "./access-kernel.mjs";
import { createClientWaker, sourcesOf } from "./client-sources.mjs";
import { Clients } from "./clients.mjs";
import { Commands } from "./commands.mjs";
import { DATA_DIR, installDataDir } from "./data.mjs";
import { Gate } from "./gate.mjs";
import { ControlledHttp } from "./http.mjs";
import {
  createNoopActivation, createNoopUnloading, installDevDiagnosis, installMainCredentials, loadDevInstrumentation,
  loadMainTierHubs, loadPluginsInclude, loadRestrictedGuard, mountHostFs, startMemorySampler,
} from "./kernel-loaders.mjs";
import { PluginLifecycle } from "./lifecycle.mjs";
import { HostLocale } from "./locale.mjs";
import { recordLogs } from "./logs.mjs";
import { installNetGuard, netRestricted } from "./net-guard.mjs";
import { installInjectableAccessor } from "./owner.mjs";
import { PluginConfig } from "./plugin-config.mjs";
import { installPluginContextIsolation, isPrivilegedHostEntry, wrapPluginContext } from "./plugin-context.mjs";
import { PluginStorage } from "./plugin-storage.mjs";
import { RustBridge } from "./rust.mjs";
import { createStatusExtras, hostInfo, installServicePolicy, networkRulesOf, selectHostExtensions, watchConfig } from "./service-policy.mjs";
import { Services } from "./services.mjs";
import { trackUnreachableSeams } from "./seams.mjs";
import { shareModules } from "./share.mjs";
import { SOURCE } from "./sources-key.mjs";
import { INTERNAL, pluginStatus, trackImportErrors, watchStatus } from "./status.mjs";
import { TierMoves, inThisHost } from "./tier-moves.mjs";
import { TIER, TIERS, UNAVAILABLE, unavailableError } from "./tiers.mjs";
import { Timers } from "./timer.mjs";
import { PluginUpgrade } from "./upgrade.mjs";
import { Usage } from "./usage.mjs";
import { PluginWindows } from "./windows.mjs";

const API = new URL("../index.mjs", import.meta.url).href;
const SHARED_FILES = { "@fuyu/plugin-base/services": new URL("../services.mjs", import.meta.url).href };
export const PLUGINS_FILE = new URL("./plugins-file.mjs", import.meta.url).href;
export const HMR = import.meta.resolve("@cordisjs/hmr");
const DIAGNOSIS_DELAY_MS = 100;

export async function startHost({
  dir, config = "plugins.yml", builtins = null, dataDir = null, appVersion = null, accessSaveMs = SAVE_AFTER_MS, locale = "zh-CN",
  apiNames = [], extensions = APP_HOST_EXTENSIONS, watch = false, dev = false, safe = null, bisect = [], faultLimit, onLog, rpc = null,
  fetchImpl = globalThis.fetch, useRealTransport = undefined, upstreamProxy = null, blockedPorts = () => [], resolveExternalToken = null,
  interceptNet = false, strictNet = false, clock = globalThis, now = Date.now, tier = "all", onlyPlugin = null, remote = null,
  memorySampling = true, idleCheckMs = undefined, upgradeTimeoutMs = undefined, suspendTimeoutMs = undefined, maxSnapshotBytes = undefined,
  enableWorkerPool = true, workerPoolOptions = {}, initialSnapshots = null, rustAllowlist = undefined, mainHostOfficialAllowlist = undefined,
  migrationSpecs = undefined, migrationClock = undefined, migrationWatchdogMs = undefined, onProgress = () => {},
  waitForOfficialWorkers = true,
} = {}) {
  if (!dir) throw new Error("startHost needs the directory that holds the plugin configuration");
  if (!TIERS.includes(tier)) throw new Error(`unknown tier ${tier}; use ${TIERS.join(", ")}`);
  const { memory, collectModuleRoots } = await startMemorySampler(memorySampling);
  let started = false;
  let unguardFs = null;
  let unguardNet = null;
  let http = null;
  let workerPool = null;
  let isolated = null;
  try {
    const restricted = tier === "restricted";
    const isWorker = tier === "worker";
    const isSubHost = restricted || isWorker || tier === "process";
    const workerPoolEnabled = Boolean(enableWorkerPool);
    const startedAt = Date.now();
    const builtinsMod = builtins || !isSubHost ? await import("./builtins.mjs") : null;
    const catalog = builtins && builtinsMod ? builtinsMod.readBuiltins(builtins) : null;
    const hostLocale = new HostLocale(locale);
    let extensionMap = {};
    const hubs = await loadMainTierHubs({
      tier, workerPoolEnabled, dir, config, dataDir, appVersion, locale, apiNames, dev, workerPoolOptions, rpc,
      getIslandControl: () => extensionMap.islandControl ?? null,
      getLocale: () => hostLocale.current(),
    });
    const peer = hubs.peer;
    workerPool = hubs.workerPool;
    isolated = hubs.isolated;

    const ctx = new Context();
    let activation;
    let unloading;
    if (isWorker) {
      activation = createNoopActivation(ctx);
      unloading = createNoopUnloading();
    } else {
      const { Activation } = await import("./activation.mjs");
      activation = new Activation({
        now,
        externalState: (id, entry) => {
          const t = entry?.options?.[TIER];
          if (t !== "worker" && t !== "process") return null;
          const hub = t === "process" ? isolated : workerPool;
          if (gate.blocked.has(id) || hub?.statusOf(id)?.state === "failed") return "failed";
          return hub?.running(id) ? "running" : "pending";
        },
      });
    }
    const gate = new Gate({ safe, limit: faultLimit, internal: INTERNAL, bisect, activation: isWorker || tier === "process" ? null : activation });
    shareModules(Object.fromEntries([...HOST_SHARED_MODULES, ...apiNames].map((name) => [name, Object.hasOwn(SHARED_FILES, name) ? SHARED_FILES[name] : API])));

    const { devLog, devTools } = await loadDevInstrumentation({ isSubHost, dir, ctx });
    const logs = recordLogs(ctx, (entry) => {
      devLog?.logger(entry);
      onLog?.(entry);
    });
    if (devLog) ctx.effect(() => devLog.install(), "development logs");
    ctx.baseUrl = pathToFileURL(dir.endsWith(sep) ? dir : dir + sep).href;
    await mountHostFs(ctx, isWorker);
    const fault = (plugin, error) => {
      devLog?.fault(plugin, error);
      ctx.emit("plugin-base/fault", plugin, error);
      return gate.fault(plugin, error);
    };
    const usage = new Usage(fault);
    const rust = new RustBridge(usage, rustAllowlist === undefined ? undefined : { allowBuiltins: rustAllowlist });
    ctx.effect(() => installPluginContextIsolation(ctx), "plugin context isolation");
    usage.install(ctx);
    const timers = new Timers(usage, clock);
    timers.install(ctx);
    const allTimers = () => ({ ...timers.counts(), ...(workerPool?.timers() ?? {}), ...(isolated?.timers() ?? {}) });
    const dataRoot = dataDir ?? join(dir, DATA_DIR);
    installDataDir(ctx, dataRoot);
    const isKnownPlugin = (id) =>
      Boolean(id && id !== "host" && ctx.loader && [...ctx.loader.entries()].some((entry) => entry.options.id === id && !INTERNAL.has(entry.options.name)));
    unguardFs = await loadRestrictedGuard({ restricted, dir, dataRoot, onlyPlugin, isPlugin: isKnownPlugin });
    const recorded = recordAccess(ctx, { dir, dataRoot, builtins, appVersion, saveAfterMs: accessSaveMs, fileName: isSubHost ? null : undefined });
    const unrecord = recorded.access.install();
    await ctx.plugin(Clients, { root: dir, mounts: builtinsMod ? builtinsMod.builtinMounts(catalog) : [] });
    const services = new Services({
      essential: builtinsMod ? builtinsMod.essentialServices(catalog?.plugins) : [],
      onUse: (plugin, name, member, info) => {
        recorded.access.service(plugin, name, member);
        if (!info?.remote) unloading.serviceUsed(name);
      },
      activate: (name) => activation.forService(name),
      extend: (name) => activation.forExtends(name),
      onEmit: (name, event, owner, deliver) => activation.forEvent(name, event, owner, deliver),
      remote,
    });
    installServicePolicy(services, ctx, { restricted });
    services.install(ctx);
    if (workerPool) services.attachInternalPeer({ connected: () => workerPool.subscribers(), publish: (n, d, o) => workerPool.forwardWindowPublish(n, d, o) });
    if (isolated) services.attachInternalPeer({ connected: () => isolated.subscribers(), publish: (n, d, o) => isolated.forwardWindowPublish(n, d, o) });
    const lifecycle = new PluginLifecycle({ suspendTimeoutMs, maxSnapshotBytes, now });
    ctx.effect(() => lifecycle.install(ctx), "plugin lifecycle");
    if (initialSnapshots) for (const [pid, snap] of Object.entries(initialSnapshots)) if (snap) lifecycle.storeSnapshot(pid, snap);
    const remoteFor = (kind, plugin, payload = {}, options = {}) =>
      peer?.forPlugin(kind, plugin, payload) ?? workerPool?.forPlugin(kind, plugin, payload, options) ?? isolated?.forPlugin(kind, plugin, payload, options) ?? null;
    if (!isWorker) {
      const { IdleUnload } = await import("./idle-unload.mjs");
      unloading = new IdleUnload({
        activation, services, timers: { counts: allTimers }, lifecycle,
        externalRunning: (id, entry) =>
          (entry?.options?.[TIER] === "worker" && Boolean(workerPool?.running(id))) ||
          (entry?.options?.[TIER] === "process" && Boolean(isolated?.running(id))),
        remoteCapture: (id, context) => remoteFor("lifecycle.capture", id, { context }),
        checkMs: idleCheckMs, now,
      });
    }
    usage.touched = (plugin) => unloading.touch(plugin);
    if (devLog && devTools) ctx.effect(() => devTools.recordCalls(services, devLog), "development call records");
    rust.install(ctx);
    if (rpc) rust.attach(rpc);
    const localServices = isSubHost ? null : services;
    const commands = new Commands({ dir, services: localServices, usage });
    commands.activate = (plugin, command) => activation.forCommand(plugin, command);
    commands.using = (plugin) => unloading.using(plugin);
    commands.touch = (plugin) => unloading.touch(plugin);
    unloading.commands = commands;
    commands.remote = (plugin, command, args) => {
      const call = remoteFor("command.run", plugin, { command, args });
      return call ? call.finally(unloading.using(plugin)) : null;
    };
    commands.remoteView = (kind, plugin, params) => remoteFor(kind, plugin, params);
    commands.install(ctx);
    if (rpc && !isSubHost) commands.attach(rpc);
    const pluginConfig = new PluginConfig({ dataRoot, services: localServices, usage });
    pluginConfig.install(ctx);
    new PluginStorage({ dataRoot, services: localServices, usage }).install(ctx);
    if (restricted) {
      for (const name of UNAVAILABLE) {
        installInjectableAccessor(ctx, name, () => {
          throw unavailableError(name);
        });
      }
    } else {
      await installMainCredentials({ isSubHost, restricted, ctx, services, rpc, pluginConfig, SOURCE, TIER, getLocale: () => hostLocale.current() });
    }
    const added = selectHostExtensions(extensions, { restricted, isSubHost }).map((extension) => {
      const instance = extension.create({ dir, dataRoot, services, usage, activation, fetchImpl });
      instance.install?.(ctx);
      if (rpc) instance.attach?.(rpc);
      return [extension.name, instance];
    });
    extensionMap = Object.fromEntries(added);
    const instances = added.map(([, instance]) => instance);
    hostLocale.install(ctx);
    if (workerPool) ctx.effect(() => hostLocale.watch((next) => workerPool.setLocale(next)), "worker pool locale");
    http = await ControlledHttp.create({
      fetchImpl,
      ...(useRealTransport === undefined ? {} : { useRealTransport }),
      upstreamProxy, blockedPorts, resolveExternalToken,
      rulesOf: networkRulesOf(ctx),
      onAllowed: (_plugin, host) => noteHost(host),
      remoteNetFetch: remote?.netFetch ? (req) => remote.netFetch(req) : null,
    });
    http.install(ctx);
    if (restricted || interceptNet || strictNet) {
      unguardNet = installNetGuard({
        strictAll: Boolean(strictNet),
        pinnedPlugin: strictNet && typeof onlyPlugin === "string" ? onlyPlugin : null,
        shouldInterceptPlugin: (id) => {
          if (!isKnownPlugin(id)) return false;
          if (restricted) return true;
          const meta = [...ctx.loader.entries()].find((item) => item.options.id === id)?.options?.[SOURCE];
          return netRestricted(meta);
        },
        sendSerialized: (req) => (remote?.netFetch ? remote.netFetch(req) : http.gateway.serializeExecute(req)),
      });
    }
    let pluginWindows = null;
    if (!restricted) {
      pluginWindows = new PluginWindows({ dir, services: localServices, usage });
      pluginWindows.install(ctx);
      if (rpc) pluginWindows.attach(rpc);
    }
    await ctx.use(Loader);
    onProgress("loader");
    trackImportErrors(ctx);
    if (devLog && devTools) ctx.effect(() => new devTools.DevPerf({ devLog, usage }).install(ctx), "development performance");
    gate.install(ctx);
    const upgrade = new PluginUpgrade({
      dir,
      pluginConfig,
      timeoutMs: upgradeTimeoutMs,
      persist: !isSubHost,
      contextForPlugin: (fiber, entry) => (isPrivilegedHostEntry(entry) ? fiber.ctx : wrapPluginContext(fiber.ctx)),
    });
    ctx.effect(() => upgrade.install(ctx), "plugin upgrade");
    activation.install(ctx);
    ctx.effect(() => unloading.install(ctx), "idle unload");
    const entriesForTier = (t) =>
      ctx.loader ? [...ctx.loader.entries()].filter((e) => e.options.disabled !== true && gate.verdict(e)?.blocked?.tier === t && !inThisHost(e)).map((e) => e.options.id) : [];
    const entryOfId = (plugin) => [...(ctx.loader?.entries() ?? [])].find((item) => item.options.id === plugin) ?? null;
    if (tier === "main") {
      gate.moves = new TierMoves({ gate, pool: workerPool, entryOf: entryOfId });
      ctx.effect(() => gate.moves.install(ctx), "plugin tier moves");
    }
    const syncWorkers = async () => {
      if (!workerPool || waitForOfficialWorkers) return workerPool?.requestSync();
      workerPool.syncInBackground(["official"]);
      await workerPool.requestSync(["third-party"]);
    };
    const unreachable = isSubHost && !isWorker ? trackUnreachableSeams(ctx) : null;
    const onClientMessage = (msg) => { for (const listener of ctx.clients.messages) listener(msg); };
    if (!isSubHost) {
      const remotePlugins = () => [...(workerPool ? entriesForTier("worker") : []), ...(isolated ? entriesForTier("process") : [])];
      connectRemoteForwards({ extensionMap, remoteFor, remotePlugins, entryOfId, unloading, locale: () => hostLocale.current() });
      if (pluginWindows) pluginWindows.forward = (plugin, params) => void remoteFor("rpc.deliver", plugin, { method: "windowEvent", params })?.catch?.(() => null);
    }
    if (workerPool) {
      workerPool.attach({ activeIds: () => entriesForTier("worker"), entryOfId, gate, moves: gate.moves, serviceHub: services, netGateway: http.gateway, lifecycle, logs, rpc, extensions: instances, onClientMessage, devLog });
      for (const event of ["plugin-base/gate", "loader/entry-init", "loader/partial-dispose"]) ctx.on(event, () => workerPool.syncInBackground());
    }
    if (isolated) {
      isolated.attach({ activeIds: () => entriesForTier("process"), entryOfId, gate, serviceHub: services, netGateway: http.gateway, lifecycle, logs, rpc, extensions: instances, onClientMessage, devLog });
    }
    ctx.clients.activate = (plugin) => activation.forPlugin(plugin);
    ctx.clients.using = (plugin) => unloading.using(plugin);
    ctx.clients.useSources(sourcesOf(ctx, peer, gate, workerPool, isolated));
    if (peer) ctx.effect(() => peer.watch(() => ctx.clients.recheck()), "restricted plugin clients");
    if (workerPool) ctx.effect(() => workerPool.watch(() => ctx.clients.recheck()), "worker pool clients");
    if (isolated) ctx.effect(() => isolated.watch(() => ctx.clients.recheck()), "isolated process clients");
    const wakeClient = createClientWaker({ ctx, peer, workerPool, isolated, activation, unloading });
    ctx.clients.remote = (plugin, method, params, window) => {
      const call = remoteFor("plugin.call", plugin, { method, params, window });
      return call ? call.finally(unloading.using(plugin)) : null;
    };
    if (dev && !isSubHost) {
      const { DEV_WATCHED, watchBuiltins } = await import("./reload.mjs");
      await ctx.loader.create({ name: HMR, config: { base: realpathSync(dir), watch: { enabled: true, debounce: 30, files: DEV_WATCHED } } });
      watchBuiltins(ctx, catalog);
    }
    const statusFlushers = new Set();
    const tierHubs = [peer, workerPool, isolated].filter(Boolean);
    const mergeTiers = (list) => tierHubs.reduce((merged, hub) => hub.merge(merged), list);
    const watchHubs = (listener) => tierHubs.map((hub) => hub.watch(listener));
    if (devLog) ctx.effect(() => watchStatus(ctx, logs, (list) => devLog.statuses(list), { gate, merge: mergeTiers, subscribe: watchHubs, flushers: statusFlushers }), "development plugin states");
    const { includeSubtree, rereads, migrationWatchdog } = await loadPluginsInclude({
      isWorker, isSubHost, pluginsFileUrl: PLUGINS_FILE, config, catalog, dir, dataDir, appVersion, tier, onlyPlugin, workerPoolEnabled,
      mainHostOfficialAllowlist, migrationSpecs, migrationClock, migrationWatchdogMs, now, ctx, services, rpc, entryOfId, watch, watchConfig, devLog, devTools,
    });
    onProgress("plugins");
    await syncWorkers();
    if (rpc && !isSubHost) void commands.syncIfChanged();
    const sampleMemory = () => (memory && collectModuleRoots ? memory.sample(collectModuleRoots(ctx, INTERNAL)) : Promise.resolve(null));
    const report = () => usage.report(ctx, allTimers(), (plugin) => gate.report(plugin), rust.counts(), memory?.snapshot() ?? null);
    const extras = createStatusExtras({ gate, report, services, ctx, commands, http, activation, unloading, devLog, instances: unreachable ? [...instances, unreachable] : instances, peer, workerPool, isolated, merge: mergeTiers });
    const status = () => mergeTiers(pluginStatus(ctx, logs, extras));
    const diagnoseAll = () =>
      devTools ? devTools.diagnose(ctx, status(), { appVersion, ignoredConfig: (plugin) => pluginConfig.ignoredKeys(plugin) }) : [];
    await installDevDiagnosis({ devLog, watch, dir, ctx, services, activities: extensionMap.pluginActivities ?? null, remoteFor, diagnoseAll, appVersion, watchStatus, logs, extras, delayMs: DIAGNOSIS_DELAY_MS, flushers: statusFlushers });
    const flushStatus = () => {
      for (let round = 0; round < 4; round += 1) {
        let flushed = false;
        for (const flush of statusFlushers) if (flush()) flushed = true;
        if (!flushed) break;
      }
    };
    const applyEntries = async (entries) => {
      await ctx.loader.root.update(entries);
      for (const next of entries) {
        if (!next?.[SOURCE]) continue;
        const found = entryOfId(next.id);
        if (found) {
          found.options[SOURCE] = next[SOURCE];
          rust.recordEntry(found, true);
        }
      }
    };
    started = true;
    return {
      ctx, logs, status,
      diagnose: (plugin) => (!devTools ? (typeof plugin === "string" ? null : []) : typeof plugin === "string" ? (diagnoseAll().find((item) => item.id === plugin) ?? null) : diagnoseAll()),
      watchStatus: (onChange, tickMs = 0, tickWhen = null) => watchStatus(ctx, logs, onChange, { ...extras, tickMs, tickWhen }),
      info: () => hostInfo(startedAt, safe, dev, includeSubtree()?.configError ?? null),
      sampleMemory,
      builtins: () => catalog?.plugins.map(({ id: bid, kind }) => ({ id: bid, kind })) ?? [],
      fault, devLog,
      reloadDev: (plugin) => (devTools ? devTools.touchDevPlugin(ctx, dir, plugin) : 0),
      reapplyConfig: (nextOnly = onlyPlugin) => includeSubtree()?.reapply?.(nextOnly) ?? Promise.resolve(),
      applyEntries,
      bisect: (off) => gate.bisect(off),
      clients: (window) => ctx.clients.list(window),
      dormantSlots: (window) => ctx.clients.dormantSlots(window),
      slotPoints: () => ctx.clients.slotPoints(),
      wakeClient,
      clientRoots: (entries) => ctx.clients.roots(entries),
      timers: allTimers,
      setPowerPolicy: (policy) => { timers.setPowerPolicy(policy); workerPool?.setPowerPolicy(policy); },
      rustListeners: () => rust.counts(),
      watchClients: (onChange) => ctx.clients.watch(onChange),
      serviceHub: services, netGateway: http.gateway, workerPool, isolated,
      ...extensionMap, extensions: instances, locale: hostLocale,
      services: () => services.list(),
      watchServices: (onChange) => services.watch(onChange),
      settle: async () => {
        await migrationWatchdog?.settle();
        await rereads();
        await unloading.settle();
        await Promise.all(ctx.loader.getTasks());
        onProgress("applied");
        await rereads();
        await migrationWatchdog?.settle();
        await syncWorkers();
        flushStatus();
      },
      access: (plugin) => remoteFor("access", plugin) ?? recorded.summary(plugin),
      tier, peer, commands,
      restrictedIds: () => [...ctx.loader.entries()].filter((entry) => entry.options[TIER] === "restricted").map((entry) => entry.options.id),
      isolatedIds: () => entriesForTier("process"),
      activation, unloading, lifecycle,
      saveAccess: () => recorded.access.save(),
      stop: async () => {
        if (isolated) isolated.stopped = true;
        if (pluginWindows) pluginWindows.stopped = true;
        try {
          await workerPool?.stop();
          await ctx.fiber.dispose();
        } finally {
          unguardNet?.(); unguardFs?.();
          await http?.gateway?.close(); await memory?.stop();
          recorded.access.save(); unrecord();
        }
      },
    };
  } finally {
    if (!started) {
      await workerPool?.stop();
      unguardNet?.(); unguardFs?.();
      await http?.gateway?.close(); await memory?.stop();
    }
  }
}
