import { realpathSync } from "node:fs";
import { join, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { ownsService, serviceScope } from "@fuyu/plugin-manifest/names";
import Fs from "@cordisjs/fs";
import NodeFs from "@cordisjs/fs-node";
import Loader from "@cordisjs/loader";
import { Context } from "cordis";
import { APP_HOST_EXTENSIONS } from "../app/host.mjs";
import { EXPERIMENTAL_SERVICES, HOST_SHARED_MODULES, PEER_WINDOW } from "../protocol.mjs";
import { SAVE_AFTER_MS } from "./access.mjs";
import { recordAccess } from "./access-kernel.mjs";
import { Activation } from "./activation.mjs";
import { IdleUnload } from "./idle-unload.mjs";
import { PluginLifecycle } from "./lifecycle.mjs";
import { entryOf, installInjectableAccessor } from "./owner.mjs";
import { PeerHub, TIER, TIERS, UNAVAILABLE, unavailableError } from "./peer.mjs";
import { builtinMounts, essentialServices, readBuiltins } from "./builtins.mjs";
import { createClientWaker, sourcesOf } from "./client-sources.mjs";
import { Clients } from "./clients.mjs";
import { Commands } from "./commands.mjs";
import { DATA_DIR, installDataDir } from "./data.mjs";
import { installRestrictedFsGuard } from "./fs-guard.mjs";
import { Gate } from "./gate.mjs";
import { ControlledHttp } from "./http.mjs";
import { DevLog } from "./dev-log.mjs";
import { recordCalls } from "./dev-calls.mjs";
import { DevConsole } from "./dev-console.mjs";
import { diagnose } from "./diagnose.mjs";
import { touchDevPlugin, watchDevBuilds } from "./dev-reload.mjs";
import { recordLogs } from "./logs.mjs";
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
import { Services, serviceError } from "./services.mjs";
import { shareModules } from "./share.mjs";
import { SOURCE } from "./sources.mjs";
import { INTERNAL, pluginStatus, trackImportErrors, watchStatus } from "./status.mjs";
import { Timers } from "./timer.mjs";
import { Usage } from "./usage.mjs";
import { PluginWindows } from "./windows.mjs";

const API = new URL("../index.mjs", import.meta.url).href;
const SHARED_FILES = { "@fuyu/plugin-base/services": new URL("../services.mjs", import.meta.url).href };
export const PLUGINS_FILE = new URL("./plugins-file.mjs", import.meta.url).href;
export const HMR = import.meta.resolve("@cordisjs/hmr");
const REREAD_AFTER_MS = [50, 400];
const DIAGNOSIS_DELAY_MS = 100;

async function watchConfig(ctx, id) {
  const include = [...ctx.loader.entries()].find((entry) => entry.id === id)?.subtree;
  if (!include?.filename) throw new Error("the plugin configuration did not load, so it cannot be watched");
  const watcher = ctx.std.fs.watch(pathToFileURL(include.filename));
  let pending = [];
  let idle = Promise.resolve();
  let release = null;
  let round = 0;
  const done = () => {
    release?.();
    release = null;
  };
  const reread = () => {
    pending.forEach(clearTimeout);
    if (!release) idle = new Promise((resolve) => (release = resolve));
    const mine = ++round;
    const last = REREAD_AFTER_MS.length - 1;
    const finish = () => mine === round && done();
    pending = REREAD_AFTER_MS.map((ms, index) => setTimeout(() => (index === last ? Promise.resolve(include.refresh()).finally(finish) : include.refresh()), ms));
  };
  ctx.effect(
    () => () => {
      pending.forEach(clearTimeout);
      done();
    },
    "plugin configuration rereads",
  );
  watcher.on("change", reread);
  await new Promise((resolve) => watcher.on("ready", resolve));
  await include.refresh();
  return () => idle;
}

function hostInfo(startedAt, safe, dev) {
  const memory = process.memoryUsage();
  const cpu = process.cpuUsage();
  return {
    pid: process.pid,
    node: process.versions.node,
    startedAt,
    safe,
    dev,
    rssBytes: memory.rss,
    heapUsedBytes: memory.heapUsed,
    externalBytes: memory.external,
    arrayBuffersBytes: memory.arrayBuffers,
    cpuMs: Math.round((cpu.user + cpu.system) / 1000),
  };
}

export async function startHost({ dir, config = "plugins.yml", builtins = null, dataDir = null, appVersion = null, accessSaveMs = SAVE_AFTER_MS, locale = "zh-CN", apiNames = [], extensions = APP_HOST_EXTENSIONS, watch = false, dev = false, safe = null, bisect = [], faultLimit, onLog, rpc = null, fetchImpl = globalThis.fetch, clock = globalThis, tier = "all", onlyPlugin = null, remote = null, memorySampling = true, idleCheckMs = undefined, upgradeTimeoutMs = undefined, suspendTimeoutMs = undefined, maxSnapshotBytes = undefined } = {}) {
  if (!dir) throw new Error("startHost needs the directory that holds the plugin configuration");
  if (!TIERS.includes(tier)) throw new Error(`unknown tier ${tier}; use ${TIERS.join(", ")}`);
  const memory = new MemorySampler({ enabled: memorySampling });
  await memory.start();
  let started = false;
  let unguardFs = null;
  try {
  const restricted = tier === "restricted";
  const peer = tier === "main" ? new PeerHub() : null;
  const startedAt = Date.now();
  const catalog = builtins ? readBuiltins(builtins) : null;
  const activation = new Activation();
  const gate = new Gate({ safe, limit: faultLimit, internal: INTERNAL, bisect, activation });
  shareModules(Object.fromEntries([...HOST_SHARED_MODULES, ...apiNames].map((name) => [name, Object.hasOwn(SHARED_FILES, name) ? SHARED_FILES[name] : API])));
  const ctx = new Context();
  const devLog = restricted ? null : new DevLog({ dir, ctx });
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
  const dataRoot = dataDir ?? join(dir, DATA_DIR);
  installDataDir(ctx, dataRoot);
  if (restricted) {
    unguardFs = installRestrictedFsGuard({
      dir,
      dataRoot,
      hostRoots: [fileURLToPath(new URL("../../../..", import.meta.url)), fileURLToPath(new URL("../..", import.meta.url))],
      pinnedPlugin: onlyPlugin,
      isPlugin: (id) => Boolean(id && id !== "host" && ctx.loader && [...ctx.loader.entries()].some((entry) => entry.options.id === id && !INTERNAL.has(entry.options.name))),
    });
  }
  const recorded = recordAccess(ctx, { dir, dataRoot, builtins, appVersion, saveAfterMs: accessSaveMs, fileName: restricted ? null : undefined });
  const unrecord = recorded.access.install();
  await ctx.plugin(Clients, { root: dir, mounts: builtinMounts(catalog) });
  const services = new Services({ essential: essentialServices(catalog?.plugins), onUse: (plugin, name, member) => {
    recorded.access.service(plugin, name, member);
    unloading.serviceUsed(name);
  }, activate: (name) => activation.forService(name), extend: (name) => activation.forExtends(name), onEmit: (name, event, owner, deliver) => activation.forEvent(name, event, owner, deliver), remote });
  services.allowed = (who, name) => {
    const entry = who.ctx ? entryOf(who.ctx) : who.plugin && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options.id === who.plugin) : null;
    const meta = entry?.options?.[SOURCE];
    if (name === "approvals/v1") {
      if (restricted || who.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted") {
        throw serviceError("forbidden", "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page", { service: name });
      }
      if (who.event) {
        const isBuiltin = meta?.source === "builtin";
        const isAppWindow = Boolean(who.window && !who.plugin);
        if (!isBuiltin && !isAppWindow) {
          const declared = meta?.declared?.permissions ?? entry?.options?.permissions ?? [];
          if (!declared.includes("approvals:read")) {
            throw serviceError("permission-undeclared", 'approvals/v1 requires "approvals:read" in fuyu.permissions', { service: name, permission: "approvals:read" });
          }
        }
      }
    }
    if (name === "system-control/v1" && who.event) {
      const isBuiltin = meta?.source === "builtin";
      const isAppWindow = Boolean(who.window && !who.plugin);
      if (!isBuiltin && !isAppWindow) {
        const declared = meta?.declared?.permissions ?? entry?.options?.permissions ?? [];
        if (!declared.includes("system:read")) {
          throw serviceError("permission-undeclared", 'system-control/v1 requires "system:read" in fuyu.permissions', { service: name, permission: "system:read" });
        }
      }
    }
    if (name === "pointer-monitor/v1") {
      if (restricted || who.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted") {
        throw serviceError("forbidden", "a plugin installed by hand cannot access pointer-monitor/v1; install it from the market or trust it on the plugins page", { service: name });
      }
      if (who.event) {
        if (who.window) {
          throw serviceError("forbidden", "pointer-monitor/v1 events are only available to a plugin's host part", { service: name });
        }
        const isBuiltin = meta?.source === "builtin";
        if (!isBuiltin) {
          const declared = meta?.declared?.permissions ?? entry?.options?.permissions ?? [];
          const needsRegion = who.event === "regionEnter" || who.event === "regionLeave";
          const needsGlobal = who.event === "move";
          const ok = needsRegion
            ? declared.includes("pointer:region")
            : needsGlobal
              ? declared.includes("pointer:global")
              : declared.includes("pointer:region") || declared.includes("pointer:global");
          if (!ok) {
            const needed = needsRegion ? "pointer:region" : needsGlobal ? "pointer:global" : "pointer:region";
            throw serviceError("permission-undeclared", `pointer-monitor/v1 requires "${needed}" in fuyu.permissions`, { service: name, permission: needed });
          }
        }
      }
    }
    if (!EXPERIMENTAL_SERVICES.includes(name)) return;
    if (!meta || meta.source === "builtin" || (meta.declared?.experimental ?? []).includes(name)) return;
    throw serviceError("experimental-required", `${name} is experimental; add "${name}" to fuyu.experimental in package.json to use it`, { service: name });
  };
  services.mayProvide = (who, name) => {
    const meta = entryOf(who)?.options?.[SOURCE];
    if (!meta?.package || meta.source === "builtin" || ownsService(meta.package, name) || (meta.declared?.replaces ?? []).includes(name)) return;
    const scope = serviceScope(meta.package);
    const rule = scope ? `its services are named ${scope}.<name>/v1` : "only a plugin named @scope/name can provide services";
    throw serviceError("service-scope", `${meta.package} cannot provide ${name}: ${rule}; to replace a built-in service, list it in fuyu.replaces`, { service: name });
  };
  services.install(ctx);
  const lifecycle = new PluginLifecycle({ suspendTimeoutMs, maxSnapshotBytes });
  ctx.effect(() => lifecycle.install(ctx), "plugin lifecycle");
  const unloading = new IdleUnload({ activation, services, timers, lifecycle, checkMs: idleCheckMs });
  usage.touched = (plugin) => unloading.touch(plugin);
  if (devLog) ctx.effect(() => recordCalls(services, devLog), "development call records");
  const rust = new RustBridge(usage);
  rust.install(ctx);
  if (rpc) rust.attach(rpc);
  const commands = new Commands({ dir, services, usage });
  commands.activate = (plugin, command) => activation.forCommand(plugin, command);
  commands.using = (plugin) => unloading.using(plugin);
  commands.touch = (plugin) => unloading.touch(plugin);
  unloading.commands = commands;
  commands.remote = (plugin, command, args) => peer?.forPlugin("command.run", plugin, { command, args }) ?? null;
  commands.remoteView = (kind, plugin, params) => peer?.forPlugin(kind, plugin, params) ?? null;
  commands.install(ctx);
  if (rpc && !restricted) commands.attach(rpc);
  const pluginConfig = new PluginConfig({ dataRoot, services, usage });
  pluginConfig.install(ctx);
  new PluginStorage({ dataRoot, services, usage }).install(ctx);
  if (restricted) {
    for (const name of UNAVAILABLE) {
      installInjectableAccessor(ctx, name, () => {
        throw unavailableError(name);
      });
    }
  } else {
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
  const added = (restricted ? [] : extensions).map((extension) => {
    const instance = extension.create({ dir, dataRoot, services, usage, activation, fetchImpl });
    instance.install?.(ctx);
    if (rpc) instance.attach?.(rpc);
    return [extension.name, instance];
  });
  const instances = added.map(([, instance]) => instance);
  const hostLocale = new HostLocale(locale);
  hostLocale.install(ctx);
  const http = new ControlledHttp({ fetchImpl });
  http.install(ctx);
  if (!restricted) {
    const windows = new PluginWindows({ dir, services, usage });
    windows.install(ctx);
    if (rpc) windows.attach(rpc);
  }
  await ctx.use(Loader);
  trackImportErrors(ctx);
  if (devLog) ctx.effect(() => new DevPerf({ devLog, usage }).install(ctx), "development performance");
  gate.install(ctx);
  const upgrade = new PluginUpgrade({ dir, pluginConfig, timeoutMs: upgradeTimeoutMs, persist: !restricted });
  ctx.effect(() => upgrade.install(ctx), "plugin upgrade");
  activation.install(ctx);
  ctx.effect(() => unloading.install(ctx), "idle unload");
  ctx.clients.activate = (plugin) => activation.forPlugin(plugin);
  ctx.clients.using = (plugin) => unloading.using(plugin);
  ctx.clients.useSources(sourcesOf(ctx, peer, gate));
  if (peer) ctx.effect(() => peer.watch(() => ctx.clients.recheck()), "restricted plugin clients");
  const wakeClient = createClientWaker({ ctx, peer, activation, unloading });
  ctx.clients.remote = (plugin, method, params, window) => peer?.forPlugin("plugin.call", plugin, { method, params, window }) ?? null;
  if (dev) {
    await ctx.loader.create({ name: HMR, config: { base: realpathSync(dir), watch: { enabled: true, debounce: 30, files: DEV_WATCHED } } });
    watchBuiltins(ctx, catalog);
  }
  if (devLog) ctx.effect(() => watchStatus(ctx, logs, (list) => devLog.statuses(list), { gate }), "development plugin states");
  const id = await ctx.loader.create({ name: PLUGINS_FILE, config: { path: config, builtins: catalog?.plugins ?? [], dir, appVersion, tier, onlyPlugin } });
  const rereads = watch ? await watchConfig(ctx, id) : () => null;
  if (devLog && watch) {
    const include = [...ctx.loader.entries()].find((entry) => entry.id === id)?.subtree;
    watchDevBuilds(ctx, { dir, include, onReload: (roots) => devLog.reloaded(roots) });
  }
  if (rpc) void commands.syncIfChanged();
  const sampleMemory = () => memory.sample(collectModuleRoots(ctx, INTERNAL));
  const report = () => usage.report(ctx, timers.counts(), (plugin) => gate.report(plugin), rust.counts(), memory.snapshot());
  const extras = {
    gate,
    usage: report,
    services: () => services.list(),
    clients: () => ctx.clients.list(),
    unreachableClients: () => ctx.clients.unreachable(),
    undeclaredCommands: (plugin) => commands.undeclaredOf(plugin),
    undeclaredNetwork: (plugin) => http.undeclaredOf(plugin),
    statusExtra: (plugin, state) => {
      const parts = [activation.status(plugin), unloading.status(plugin), devLog?.statusOf(plugin), ...instances.map((instance) => instance.statusOf?.(plugin, state))].filter(Boolean);
      return parts.length > 0 ? Object.assign({}, ...parts) : null;
    },
    subscribe: (listener) => [
      ...instances.filter((instance) => typeof instance.watch === "function").map((instance) => instance.watch(listener)),
      services.watch(listener),
      ...(peer ? [peer.watch(listener)] : []),
      ctx.clients.watch(listener),
      commands.watch(listener),
      http.watch(listener),
    ],
  };
  const status = () => (peer ? peer.merge(pluginStatus(ctx, logs, extras)) : pluginStatus(ctx, logs, extras));
  const diagnoseAll = () => diagnose(ctx, status(), { appVersion, ignoredConfig: (plugin) => pluginConfig.ignoredKeys(plugin) });
  if (devLog) {
    const devConsole = watch ? new DevConsole({ dir, devLog, services, activities: Object.fromEntries(added).pluginActivities ?? null }) : null;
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
    ctx,
    logs,
    status,
    diagnose: (plugin) => (typeof plugin === "string" ? (diagnoseAll().find((item) => item.id === plugin) ?? null) : diagnoseAll()),
    watchStatus: (onChange, tickMs = 0) => watchStatus(ctx, logs, (list) => onChange(peer ? peer.merge(list) : list), { ...extras, tickMs }),
    info: () => hostInfo(startedAt, safe, dev),
    sampleMemory,
    builtins: () => catalog?.plugins.map(({ id, kind }) => ({ id, kind })) ?? [],
    fault,
    devLog,
    reloadDev: (plugin) => touchDevPlugin(ctx, dir, plugin),
    bisect: (off) => gate.bisect(off),
    clients: (window) => ctx.clients.list(window),
    dormantSlots: (window) => ctx.clients.dormantSlots(window),
    wakeClient,
    clientRoots: (entries) => ctx.clients.roots(entries),
    timers: () => timers.counts(),
    setPowerPolicy: (policy) => timers.setPowerPolicy(policy),
    rustListeners: () => rust.counts(),
    watchClients: (onChange) => ctx.clients.watch(onChange),
    serviceHub: services,
    ...Object.fromEntries(added),
    extensions: instances,
    locale: hostLocale,
    services: () => services.list(),
    watchServices: (onChange) => services.watch(onChange),
    settle: async () => {
      await rereads();
      await unloading.settle();
      return Promise.all(ctx.loader.getTasks());
    },
    access: (plugin) => peer?.forPlugin("access", plugin, {}) ?? recorded.summary(plugin),
    tier,
    peer,
    commands,
    restrictedIds: () => [...ctx.loader.entries()].filter((entry) => entry.options[TIER] === "restricted").map((entry) => entry.options.id),
    activation,
    unloading,
    lifecycle,
    saveAccess: () => recorded.access.save(),
    stop: async () => {
      try {
        await ctx.fiber.dispose();
      } finally {
        unguardFs?.();
        await memory.stop();
        recorded.access.save();
        unrecord();
      }
    },
  };
  } finally {
    if (!started) {
      unguardFs?.();
      await memory.stop();
    }
  }
}
