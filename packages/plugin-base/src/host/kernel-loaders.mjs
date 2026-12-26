import { fileURLToPath } from "node:url";

export function createNoopActivation(ctx) {
  return {
    activated: new Map(),
    verdict: () => null,
    status: () => null,
    install: () => () => {},
    entries: () => (ctx.loader ? [...ctx.loader.entries()] : []),
    entryOf: (id) => (ctx.loader ? [...ctx.loader.entries()].find((e) => e.options.id === id) ?? null : null),
    activate: async () => true,
    forService: () => null,
    forExtends: () => null,
    forEvent: () => null,
    forCommand: () => null,
    forPlugin: () => null,
    forWindow: () => null,
    forUri: () => null,
  };
}

export function createNoopUnloading() {
  return {
    touch() {},
    serviceUsed() {},
    using: () => () => {},
    status: () => null,
    install: () => () => {},
    check: () => [],
    settle: () => Promise.resolve(),
  };
}

export async function startMemorySampler(enabled) {
  if (!enabled) return { memory: null, collectModuleRoots: null };
  const memMod = await import("./memory.mjs");
  const memory = new memMod.MemorySampler({ enabled: true });
  await memory.start();
  return { memory, collectModuleRoots: memMod.collectModuleRoots };
}

export async function loadMainTierHubs({
  tier, workerPoolEnabled, dir, config, dataDir, appVersion, locale, apiNames, dev, workerPoolOptions, rpc, getIslandControl, getLocale,
}) {
  if (tier !== "main") return { peer: null, faultNotifier: null, isolated: null, workerPool: null };
  const [{ PeerHub }, { FaultNotifier }, { IsolatedProcessHub }] = await Promise.all([
    import("./peer.mjs"),
    import("./fault-notice.mjs"),
    import("./isolated-hub.mjs"),
  ]);
  const peer = new PeerHub();
  const faultNotifier = new FaultNotifier({
    rpc,
    getIslandControl,
    getLocale,
    onNotified: workerPoolOptions?.onFaultNotice ?? null,
  });
  const isolated = new IsolatedProcessHub({ faultNotifier });
  let workerPool = null;
  if (workerPoolEnabled) {
    const { WorkerPoolHub } = await import("./worker-pool.mjs");
    workerPool = new WorkerPoolHub({ dir, config, dataDir, appVersion, locale, apiNames, dev, ...workerPoolOptions, faultNotifier });
  }
  return { peer, faultNotifier, isolated, workerPool };
}

export async function loadDevInstrumentation({ isSubHost, dir, ctx }) {
  if (isSubHost) return { devLog: null, devTools: null };
  const [{ DevLog }, { recordCalls }, { diagnose }, { touchDevPlugin, watchDevBuilds }, { DevPerf }] = await Promise.all([
    import("./dev-log.mjs"),
    import("./dev-calls.mjs"),
    import("./diagnose.mjs"),
    import("./dev-reload.mjs"),
    import("./perf.mjs"),
  ]);
  return { devLog: new DevLog({ dir, ctx }), devTools: { recordCalls, diagnose, touchDevPlugin, watchDevBuilds, DevPerf } };
}

export async function mountHostFs(ctx, isWorker) {
  if (isWorker) {
    ctx.provide("std:fs", { baseUrl: new URL(ctx.baseUrl) });
    return;
  }
  const [{ default: Fs }, { default: NodeFs }] = await Promise.all([import("@cordisjs/fs"), import("@cordisjs/fs-node")]);
  await ctx.use(Fs, { baseUrl: ctx.baseUrl });
  await ctx.use(NodeFs);
}

export async function loadRestrictedGuard({ restricted, dir, dataRoot, onlyPlugin, isPlugin }) {
  if (!restricted) return null;
  const { installRestrictedFsGuard } = await import("./fs-guard.mjs");
  return installRestrictedFsGuard({
    dir,
    dataRoot,
    hostRoots: [fileURLToPath(new URL("../../../..", import.meta.url)), fileURLToPath(new URL("../..", import.meta.url)), fileURLToPath(new URL(".", import.meta.url))],
    pinnedPlugin: typeof onlyPlugin === "string" ? onlyPlugin : null,
    isPlugin,
  });
}

export async function installMainCredentials({ isSubHost, restricted, ctx, services, rpc, pluginConfig, SOURCE, TIER, getLocale = () => "zh-CN" }) {
  if (restricted || isSubHost) return;
  const [{ PluginSecrets }, { PluginAccounts }, { PluginBiometrics }] = await Promise.all([
    import("./secrets.mjs"),
    import("./accounts.mjs"),
    import("./biometrics.mjs"),
  ]);
  const secrets = new PluginSecrets({ services });
  secrets.install(ctx);
  if (rpc) secrets.attach(rpc);
  pluginConfig.secrets = secrets;
  const entryOf = (plugin) => [...(ctx.loader?.entries() ?? [])].find((entry) => entry.options?.id === plugin) ?? null;
  const networkOf = (plugin) => {
    const meta = entryOf(plugin)?.options?.[SOURCE];
    return meta && meta.source !== "builtin" ? (meta.declared?.network ?? []) : null;
  };
  const accounts = new PluginAccounts({ services, networkOf });
  accounts.install(ctx);
  if (rpc) accounts.attach(rpc);
  const pluginOf = (plugin) => {
    const entry = entryOf(plugin);
    if (!entry) return null;
    const meta = entry.options?.[SOURCE] ?? null;
    const permissions = Array.isArray(meta?.declared?.permissions)
      ? meta.declared.permissions
      : Array.isArray(meta?.permissions)
        ? meta.permissions
        : Array.isArray(entry.options?.permissions)
          ? entry.options.permissions
          : [];
    return {
      restricted: Boolean(TIER && entry.options?.[TIER] === "restricted"),
      permissions,
      displayName: meta?.displayName ?? null,
    };
  };
  const biometrics = new PluginBiometrics({ services, pluginOf, getLocale });
  biometrics.install(ctx);
  if (rpc) biometrics.attach(rpc);
}

export async function prepareAndWatchBuiltinMigration({
  isSubHost,
  dir,
  config,
  dataDir,
  migrationSpecs,
  migrationClock,
  migrationWatchdogMs,
  now,
  ctx,
  services,
  rpc,
  getEntry,
  reapply,
}) {
  if (isSubHost) return null;
  const migration = await import("./builtin-migration.mjs");
  const log = ctx.logger("builtin-migration");
  const clearActiveSpecs = migrationSpecs !== undefined ? migration.setActiveMigrationSpecs(dir, migrationSpecs) : null;
  const notifyRust = () => {
    if (rpc) void rpc.call("builtins.migrationSync", {}).catch(() => null);
  };
  let watchdog;
  try {
    migration.prepareBuiltinMigration({
      dir,
      config,
      dataDir,
      ...(migrationSpecs !== undefined ? { specs: migrationSpecs } : {}),
      now,
    });
    notifyRust();
    watchdog = new migration.BuiltinMigrationWatchdog({
      dir,
      ...(config !== undefined ? { config } : {}),
      ...(migrationSpecs !== undefined ? { specs: migrationSpecs } : {}),
      ...(migrationClock !== undefined ? { clock: migrationClock } : {}),
      ...(migrationWatchdogMs !== undefined ? { watchdogMs: migrationWatchdogMs } : {}),
      now,
      services,
      getEntry,
      reapply,
      onSync: notifyRust,
      onError: (error) => log.warn(error),
    });
  } catch (error) {
    migration.holdBuiltins(dir, null, `builtin migration failed: ${error?.message ?? error}`);
    log.warn(error);
    clearActiveSpecs?.();
    return null;
  }
  ctx.effect(() => {
    const offWatchdog = watchdog.install(ctx);
    return () => {
      clearActiveSpecs?.();
      offWatchdog();
    };
  }, "builtin migration watchdog");
  return watchdog;
}

const withoutUsage = (merge) => (list) => merge(list).map((status) => ({ ...status, usage: undefined }));

export async function installDevDiagnosis({ devLog, watch, dir, ctx, services, activities, remoteFor, diagnoseAll, appVersion, watchStatus, logs, extras, delayMs, flushers = null }) {
  if (!devLog) return;
  let devConsole = null;
  if (watch) {
    const { DevConsole } = await import("./dev-console.mjs");
    devConsole = new DevConsole({ dir, devLog, services, activities, remoteFor });
    ctx.effect(() => () => devConsole.close(), "development console");
  }
  const writeDiagnosis = () => {
    devConsole?.sync();
    devLog.diagnosis(devLog.devIds().length > 0 ? diagnoseAll() : [], { appVersion });
  };
  ctx.effect(() => watchStatus(ctx, logs, writeDiagnosis, { ...extras, usage: undefined, merge: withoutUsage(extras.merge), delayMs, flushers }), "development diagnosis");
  writeDiagnosis();
}

export async function loadPluginsInclude({
  isWorker, isSubHost, pluginsFileUrl, config, catalog, dir, dataDir, appVersion, tier, onlyPlugin, workerPoolEnabled,
  mainHostOfficialAllowlist, migrationSpecs, migrationClock, migrationWatchdogMs, now, ctx, services, rpc, entryOfId, watch, watchConfig, devLog, devTools,
}) {
  if (isWorker) return { includeSubtree: () => null, rereads: () => null, migrationWatchdog: null };
  let includeSubtree = () => [...(ctx.loader?.entries() ?? [])].find((entry) => entry.options?.name === pluginsFileUrl)?.subtree ?? null;
  let pendingReapply = false;
  let loaderReady = false;
  const migrationWatchdog = await prepareAndWatchBuiltinMigration({
    isSubHost, dir, config, dataDir, migrationSpecs, migrationClock, migrationWatchdogMs, now, ctx, services, rpc,
    getEntry: entryOfId,
    reapply: () => {
      const sub = includeSubtree();
      if (!loaderReady || !sub?.reapply) {
        pendingReapply = true;
        return Promise.resolve();
      }
      return sub.reapply(onlyPlugin);
    },
  });
  const id = await ctx.loader.create({
    name: pluginsFileUrl,
    config: {
      path: config,
      builtins: catalog?.plugins ?? [],
      dir,
      appVersion,
      tier,
      onlyPlugin,
      enableWorkerPool: workerPoolEnabled,
      ...(mainHostOfficialAllowlist !== undefined ? { mainHostOfficialAllowlist } : {}),
      ...(migrationSpecs !== undefined ? { migrationSpecs } : {}),
    },
  });
  includeSubtree = () => [...ctx.loader.entries()].find((entry) => entry.id === id)?.subtree;
  loaderReady = true;
  migrationWatchdog?.evaluate();
  await migrationWatchdog?.settle();
  if (pendingReapply) {
    pendingReapply = false;
    await includeSubtree()?.reapply?.(onlyPlugin);
  }
  if (rpc && !isSubHost && catalog) void includeSubtree()?.followWith((report) => rpc.call("builtins.follow", report).catch(() => null));
  const rereads = watch ? await watchConfig(ctx, id) : () => null;
  if (devLog && devTools && watch) devTools.watchDevBuilds(ctx, { dir, include: includeSubtree(), onReload: (roots) => devLog.reloaded(roots) });
  return { includeSubtree, rereads, migrationWatchdog };
}
