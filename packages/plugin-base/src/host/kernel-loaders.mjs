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
    hostRoots: [fileURLToPath(new URL("../../../..", import.meta.url)), fileURLToPath(new URL("../..", import.meta.url))],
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
