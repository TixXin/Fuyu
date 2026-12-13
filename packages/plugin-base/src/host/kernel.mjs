import { realpathSync } from "node:fs";
import { join, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import Fs from "@cordisjs/fs";
import NodeFs from "@cordisjs/fs-node";
import Loader from "@cordisjs/loader";
import { Context } from "cordis";
import { APP_HOST_EXTENSIONS } from "../app/host.mjs";
import { HOST_SHARED_MODULES } from "../protocol.mjs";
import { SAVE_AFTER_MS, noteHost } from "./access.mjs";
import { recordAccess } from "./access-kernel.mjs";
import { Activation } from "./activation.mjs";
import { IdleUnload } from "./idle-unload.mjs";
import { IsolatedProcessHub } from "./isolated-hub.mjs";
import { PluginLifecycle } from "./lifecycle.mjs";
import { installInjectableAccessor } from "./owner.mjs";
import { PeerHub, TIER, TIERS, UNAVAILABLE, unavailableError } from "./peer.mjs";
import { builtinMounts, essentialServices, readBuiltins } from "./builtins.mjs";
import { createClientWaker, sourcesOf } from "./client-sources.mjs";
import { Clients } from "./clients.mjs";
import { Commands } from "./commands.mjs";
import { DATA_DIR, installDataDir } from "./data.mjs";
import { FaultNotifier } from "./fault-notice.mjs";
import { installRestrictedFsGuard } from "./fs-guard.mjs";
import { Gate } from "./gate.mjs";
import { ControlledHttp } from "./http.mjs";
import { DevLog } from "./dev-log.mjs";
import { recordCalls } from "./dev-calls.mjs";
import { DevConsole } from "./dev-console.mjs";
import { diagnose } from "./diagnose.mjs";
import { touchDevPlugin, watchDevBuilds } from "./dev-reload.mjs";
import { recordLogs } from "./logs.mjs";
import { installNetGuard } from "./net-guard.mjs";
import { PluginConfig } from "./plugin-config.mjs";
import { PluginStorage } from "./plugin-storage.mjs";
import { PluginUpgrade } from "./upgrade.mjs";
import { DevPerf } from "./perf.mjs";
import { DEV_WATCHED, watchBuiltins } from "./reload.mjs";
import { HostLocale } from "./locale.mjs";
import { MemorySampler, collectModuleRoots } from "./memory.mjs";
import { RustBridge } from "./rust.mjs";
import { PluginAccounts } from "./accounts.mjs";
import { PluginSecrets } from "./secrets.mjs";
import { createStatusExtras, hostInfo, installServicePolicy, networkRulesOf, selectHostExtensions, watchConfig } from "./service-policy.mjs";
import { Services } from "./services.mjs";
import { shareModules } from "./share.mjs";
import { SOURCE } from "./sources.mjs";
import { INTERNAL, pluginStatus, trackImportErrors, watchStatus } from "./status.mjs";
import { Timers } from "./timer.mjs";
import { Usage } from "./usage.mjs";
import { PluginWindows } from "./windows.mjs";
import { WorkerPoolHub } from "./worker-pool.mjs";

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
  workerPoolOptions = {}, initialSnapshots = null,
} = {}) {
  if (!dir) throw new Error("startHost needs the directory that holds the plugin configuration");
  if (!TIERS.includes(tier)) throw new Error(`unknown tier ${tier}; use ${TIERS.join(", ")}`);
  const memory = new MemorySampler({ enabled: memorySampling });
  await memory.start();
  let started = false;
  let unguardFs = null;
  let unguardNet = null;
  let http = null;
  let workerPool = null;
  let isolated = null;
  try {
    const restricted = tier === "restricted";
    const isSubHost = restricted || tier === "worker" || tier === "process";
    const peer = tier === "main" ? new PeerHub() : null;
    const startedAt = Date.now();
    const catalog = builtins ? readBuiltins(builtins) : null;
    const hostLocale = new HostLocale(locale);
    let extensionMap = {};
    const faultNotifier =
      tier === "main"
        ? new FaultNotifier({
            rpc,
            getIslandControl: () => extensionMap.islandControl ?? null,
            getLocale: () => hostLocale.current(),
            onNotified: workerPoolOptions?.onFaultNotice ?? null,
          })
        : null;
    if (tier === "main") {
      workerPool = new WorkerPoolHub({ dir, config, dataDir, appVersion, locale, apiNames, dev, ...workerPoolOptions, faultNotifier });
      isolated = new IsolatedProcessHub({ faultNotifier });
    }
    const activation = new Activation({
      now,
      externalState: (id, entry) => {
        const t = entry?.options?.[TIER];
        if (t !== "worker" && t !== "process") return null;
        const hub = t === "process" ? isolated : workerPool;
        if (gate.blocked.has(id) || hub?.statusOf(id)?.state === "failed") return "failed";
        return hub?.running(id) ? "running" : "pending";
      },
    });
    const gate = new Gate({ safe, limit: faultLimit, internal: INTERNAL, bisect, activation: tier === "worker" || tier === "process" ? null : activation });
    shareModules(Object.fromEntries([...HOST_SHARED_MODULES, ...apiNames].map((name) => [name, Object.hasOwn(SHARED_FILES, name) ? SHARED_FILES[name] : API])));
    const ctx = new Context();
    const devLog = isSubHost ? null : new DevLog({ dir, ctx });
    const logs = recordLogs(ctx, (entry) => {
      devLog?.logger(entry);
      onLog?.(entry);
    });
    if (devLog) ctx.effect(() => devLog.install(), "development logs");
    ctx.baseUrl = pathToFileURL(dir.endsWith(sep) ? dir : dir + sep).href;
    await ctx.use(Fs, { baseUrl: ctx.baseUrl });
    await ctx.use(NodeFs);
    const fault = (plugin, error) => {
      devLog?.fault(plugin, error);
      ctx.emit("plugin-base/fault", plugin, error);
      return gate.fault(plugin, error);
    };
    const usage = new Usage(fault);
    usage.install(ctx);
    const timers = new Timers(usage, clock);
    timers.install(ctx);
    const allTimers = () => ({ ...timers.counts(), ...(workerPool?.timers() ?? {}), ...(isolated?.timers() ?? {}) });
    const dataRoot = dataDir ?? join(dir, DATA_DIR);
    installDataDir(ctx, dataRoot);
    const isKnownPlugin = (id) =>
      Boolean(id && id !== "host" && ctx.loader && [...ctx.loader.entries()].some((entry) => entry.options.id === id && !INTERNAL.has(entry.options.name)));
    if (restricted) {
      unguardFs = installRestrictedFsGuard({
        dir, dataRoot,
        hostRoots: [fileURLToPath(new URL("../../../..", import.meta.url)), fileURLToPath(new URL("../..", import.meta.url))],
        pinnedPlugin: typeof onlyPlugin === "string" ? onlyPlugin : null,
        isPlugin: isKnownPlugin,
      });
    }
    const recorded = recordAccess(ctx, { dir, dataRoot, builtins, appVersion, saveAfterMs: accessSaveMs, fileName: isSubHost ? null : undefined });
    const unrecord = recorded.access.install();
    await ctx.plugin(Clients, { root: dir, mounts: builtinMounts(catalog) });
    const services = new Services({
      essential: essentialServices(catalog?.plugins),
      onUse: (plugin, name, member) => {
        recorded.access.service(plugin, name, member);
        unloading.serviceUsed(name);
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
    const remoteFor = (kind, plugin, payload = {}) =>
      peer?.forPlugin(kind, plugin, payload) ?? workerPool?.forPlugin(kind, plugin, payload) ?? isolated?.forPlugin(kind, plugin, payload) ?? null;
    const unloading = new IdleUnload({
      activation, services, timers: { counts: allTimers }, lifecycle,
      externalRunning: (id, entry) =>
        (entry?.options?.[TIER] === "worker" && Boolean(workerPool?.running(id))) ||
        (entry?.options?.[TIER] === "process" && Boolean(isolated?.running(id))),
      remoteCapture: (id, context) => remoteFor("lifecycle.capture", id, { context }),
      checkMs: idleCheckMs, now,
    });
    usage.touched = (plugin) => unloading.touch(plugin);
    if (devLog) ctx.effect(() => recordCalls(services, devLog), "development call records");
    const rust = new RustBridge(usage);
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
    } else if (!isSubHost) {
      const secrets = new PluginSecrets({ services });
      secrets.install(ctx);
      if (rpc) secrets.attach(rpc);
      pluginConfig.secrets = secrets;
      const networkOf = (plugin) => {
        const meta = [...(ctx.loader?.entries() ?? [])].find((entry) => entry.options.id === plugin)?.options?.[SOURCE];
        return meta && meta.source !== "builtin" ? (meta.declared?.network ?? []) : null;
      };
      const accounts = new PluginAccounts({ services, networkOf });
      accounts.install(ctx);
      if (rpc) accounts.attach(rpc);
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
    http = new ControlledHttp({
      fetchImpl,
      ...(useRealTransport === undefined ? {} : { useRealTransport }),
      upstreamProxy, blockedPorts, resolveExternalToken,
      rulesOf: networkRulesOf(ctx),
      onAllowed: (_plugin, host) => noteHost(host),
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
          return Boolean(meta && meta.source !== "builtin" && meta.declared);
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
    trackImportErrors(ctx);
    if (devLog) ctx.effect(() => new DevPerf({ devLog, usage }).install(ctx), "development performance");
    gate.install(ctx);
    const upgrade = new PluginUpgrade({ dir, pluginConfig, timeoutMs: upgradeTimeoutMs, persist: !isSubHost });
    ctx.effect(() => upgrade.install(ctx), "plugin upgrade");
    activation.install(ctx);
    ctx.effect(() => unloading.install(ctx), "idle unload");
    const entriesForTier = (t) =>
      ctx.loader ? [...ctx.loader.entries()].filter((e) => e.options.disabled !== true && gate.verdict(e)?.blocked?.tier === t).map((e) => e.options.id) : [];
    const entryOfId = (plugin) => [...(ctx.loader?.entries() ?? [])].find((item) => item.options.id === plugin) ?? null;
    const onClientMessage = (msg) => { for (const listener of ctx.clients.messages) listener(msg); };
    if (!isSubHost) {
      if (extensionMap.pluginActivities) {
        extensionMap.pluginActivities.forward = (plugin, params) => remoteFor("rpc.deliver", plugin, { method: "activityPressed", params }) ?? false;
      }
      if (pluginWindows) {
        pluginWindows.forward = (plugin, params) => void remoteFor("rpc.deliver", plugin, { method: "windowEvent", params })?.catch?.(() => null);
      }
    }
    if (workerPool) {
      workerPool.attach({ activeIds: () => entriesForTier("worker"), entryOfId, gate, serviceHub: services, netGateway: http.gateway, lifecycle, logs, rpc, extensions: instances, onClientMessage });
      const syncWorkers = () => void workerPool.requestSync();
      ctx.on("plugin-base/gate", syncWorkers);
      ctx.on("loader/entry-init", syncWorkers);
      ctx.on("loader/partial-dispose", syncWorkers);
    }
    if (isolated) {
      isolated.attach({ activeIds: () => entriesForTier("process"), entryOfId, gate, serviceHub: services, netGateway: http.gateway, lifecycle, logs, rpc, extensions: instances, onClientMessage });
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
      await ctx.loader.create({ name: HMR, config: { base: realpathSync(dir), watch: { enabled: true, debounce: 30, files: DEV_WATCHED } } });
      watchBuiltins(ctx, catalog);
    }
    if (devLog) ctx.effect(() => watchStatus(ctx, logs, (list) => devLog.statuses(list), { gate }), "development plugin states");
    const id = await ctx.loader.create({ name: PLUGINS_FILE, config: { path: config, builtins: catalog?.plugins ?? [], dir, appVersion, tier, onlyPlugin } });
    const includeSubtree = () => [...ctx.loader.entries()].find((entry) => entry.id === id)?.subtree;
    const rereads = watch ? await watchConfig(ctx, id) : () => null;
    if (devLog && watch) watchDevBuilds(ctx, { dir, include: includeSubtree(), onReload: (roots) => devLog.reloaded(roots) });
    if (workerPool) await workerPool.requestSync();
    if (rpc && !isSubHost) void commands.syncIfChanged();
    const sampleMemory = () => memory.sample(collectModuleRoots(ctx, INTERNAL));
    const report = () => usage.report(ctx, allTimers(), (plugin) => gate.report(plugin), rust.counts(), memory.snapshot());
    const mergeTiers = (list) => {
      const withPeer = peer ? peer.merge(list) : list;
      const withWorker = workerPool ? workerPool.merge(withPeer) : withPeer;
      return isolated ? isolated.merge(withWorker) : withWorker;
    };
    const extras = createStatusExtras({ gate, report, services, ctx, commands, http, activation, unloading, devLog, instances, peer, workerPool, isolated });
    const status = () => mergeTiers(pluginStatus(ctx, logs, extras));
    const diagnoseAll = () => diagnose(ctx, status(), { appVersion, ignoredConfig: (plugin) => pluginConfig.ignoredKeys(plugin) });
    if (devLog) {
      const devConsole = watch ? new DevConsole({ dir, devLog, services, activities: extensionMap.pluginActivities ?? null }) : null;
      if (devConsole) ctx.effect(() => () => devConsole.close(), "development console");
      const writeDiagnosis = () => {
        devConsole?.sync();
        devLog.diagnosis(devLog.devIds().length > 0 ? diagnoseAll() : [], { appVersion });
      };
      ctx.effect(() => watchStatus(ctx, logs, writeDiagnosis, { ...extras, usage: undefined, delayMs: DIAGNOSIS_DELAY_MS }), "development diagnosis");
      writeDiagnosis();
    }
    started = true;
    return {
      ctx, logs, status,
      diagnose: (plugin) => (typeof plugin === "string" ? (diagnoseAll().find((item) => item.id === plugin) ?? null) : diagnoseAll()),
      watchStatus: (onChange, tickMs = 0) => watchStatus(ctx, logs, (list) => onChange(mergeTiers(list)), { ...extras, tickMs }),
      info: () => hostInfo(startedAt, safe, dev),
      sampleMemory,
      builtins: () => catalog?.plugins.map(({ id: bid, kind }) => ({ id: bid, kind })) ?? [],
      fault, devLog,
      reloadDev: (plugin) => touchDevPlugin(ctx, dir, plugin),
      reapplyConfig: (nextOnly = onlyPlugin) => includeSubtree()?.reapply?.(nextOnly) ?? Promise.resolve(),
      bisect: (off) => gate.bisect(off),
      clients: (window) => ctx.clients.list(window),
      dormantSlots: (window) => ctx.clients.dormantSlots(window),
      wakeClient,
      clientRoots: (entries) => ctx.clients.roots(entries),
      timers: allTimers,
      setPowerPolicy: (policy) => {
        timers.setPowerPolicy(policy);
        workerPool?.setPowerPolicy(policy);
      },
      rustListeners: () => rust.counts(),
      watchClients: (onChange) => ctx.clients.watch(onChange),
      serviceHub: services,
      netGateway: http.gateway,
      workerPool,
      isolated,
      ...extensionMap,
      extensions: instances,
      locale: hostLocale,
      services: () => services.list(),
      watchServices: (onChange) => services.watch(onChange),
      settle: async () => {
        await rereads();
        await unloading.settle();
        await Promise.all(ctx.loader.getTasks());
        if (workerPool) await workerPool.requestSync();
      },
      access: (plugin) => remoteFor("access", plugin) ?? recorded.summary(plugin),
      tier, peer, commands,
      restrictedIds: () => [...ctx.loader.entries()].filter((entry) => entry.options[TIER] === "restricted").map((entry) => entry.options.id),
      isolatedIds: () => entriesForTier("process"),
      activation, unloading, lifecycle,
      saveAccess: () => recorded.access.save(),
      stop: async () => {
        try {
          await workerPool?.stop();
          await ctx.fiber.dispose();
        } finally {
          unguardNet?.();
          unguardFs?.();
          await http?.gateway.close();
          await memory.stop();
          recorded.access.save();
          unrecord();
        }
      },
    };
  } finally {
    if (!started) {
      await workerPool?.stop();
      unguardNet?.();
      unguardFs?.();
      await http?.gateway.close();
      await memory.stop();
    }
  }
}
