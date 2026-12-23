import { parseArgs } from "node:util";
import { HOST_PROTOCOL, SERVICE_CALLS, WINDOW_ORIGINS } from "../protocol.mjs";
import { currentPlugin } from "./access.mjs";
import { blame } from "./blame.mjs";
import { SAFE_MODES } from "./gate.mjs";
import { attachMainTierRpc } from "./isolated-hub.mjs";
import { startHost } from "./kernel.mjs";
import { PeerLink } from "./peer.mjs";
import { createProxyFetch } from "./proxy.mjs";
import { connect, RpcError } from "./rpc.mjs";
import { openWindowSocket } from "./sockets.mjs";
import { boundCall, followShells, issueShellToken, shellWindowSnapshot } from "./window-shells.mjs";

const FORWARDED_LOGS = new Set(["error", "warn"]);
const USAGE_TICK_MS = 2000;
const HOST_TICK_MS = 5000;
const STOP_WITHIN_MS = 3000;
const PARENT_CHECK_MS = 2000;

const write = process.stdout.write.bind(process.stdout);
process.stdout.write = process.stderr.write.bind(process.stderr);

const proxyFetch = createProxyFetch(globalThis.fetch);
globalThis.fetch = proxyFetch.fetch;

const { values } = parseArgs({
  options: {
    dir: { type: "string" },
    config: { type: "string", default: "plugins.yml" },
    builtins: { type: "string" },
    "app-version": { type: "string" },
    locale: { type: "string" },
    watch: { type: "boolean", default: false },
    dev: { type: "boolean", default: false },
    safe: { type: "string" },
    bisect: { type: "string", multiple: true, default: [] },
    api: { type: "string", multiple: true, default: [] },
    origin: { type: "string", multiple: true, default: [] },
    tier: { type: "string", default: "all" },
    plugin: { type: "string" },
    "peer-port": { type: "string" },
    "peer-token": { type: "string" },
    "peer-rpc": { type: "boolean", default: false },
    "proxy-port": { type: "string" },
  },
});

const safe = values.safe && Object.hasOwn(SAFE_MODES, values.safe) ? values.safe : null;
if (values.safe && !safe) process.stderr.write(`unknown safe mode ${values.safe}; starting every plugin\n`);

let host = null;
let windows = null;
let link = null;
let stopping = null;
const earlyFaults = [];

function toRpcError(error) {
  if (error instanceof RpcError) return error;
  const code = typeof error?.code === "string" ? error.code : "failed";
  const data =
    error?.data !== undefined
      ? error.data
      : error?.host || error?.reason
        ? { ...(error.host ? { host: error.host } : {}), ...(error.reason ? { reason: error.reason } : {}) }
        : undefined;
  return new RpcError(code, String(error?.message ?? error), data);
}

function stop(code) {
  stopping ??= (async () => {
    setTimeout(() => process.exit(code), STOP_WITHIN_MS);
    try {
      link?.close();
      await windows?.close();
      await host?.stop();
    } finally {
      process.exit(code);
    }
  })();
  return stopping;
}

const rpc = connect({ input: process.stdin, write, onClose: () => stop(0) });

const parent = process.ppid;
if (parent > 1) {
  setInterval(() => {
    try {
      process.kill(parent, 0);
    } catch (error) {
      if (error?.code === "ESRCH") void stop(0);
    }
  }, PARENT_CHECK_MS).unref();
}

function extensionCall(method, params, window, plugin) {
  for (const extension of host.extensions) {
    const handled = extension.windowCall?.(method, params, window, plugin);
    if (handled) return handled;
  }
  return null;
}

function activePlugin() {
  const id = currentPlugin();
  if (!id || id === "host") return null;
  if (!host) return id;
  return [...host.ctx.loader.entries()].some((entry) => entry.options.id === id) ? id : null;
}

function stray(kind, error) {
  const plugin = activePlugin() ?? (host ? blame(host.ctx, error) : null);
  const entry = { at: Date.now(), type: "error", name: plugin ?? "host", plugin, text: `${kind} ${plugin ? `in plugin ${plugin}` : "outside any plugin"}: ${String(error?.stack ?? error)}` };
  host?.logs.push(entry);
  rpc.notify("log", entry);
  if (!plugin) {
    if ((values.tier === "restricted" || values.tier === "process") && host && kind === "unhandled rejection") return;
    return void stop(1);
  }
  if (values.tier === "process") void link?.call("isolated.fault", { message: String(error?.stack ?? error) }).catch(() => null);
  if (host) host.fault(plugin, error);
  else earlyFaults.push({ plugin, error, entry });
}

process.on("uncaughtException", (error) => stray("uncaught exception", error));
process.on("unhandledRejection", (reason) => stray("unhandled rejection", reason));
rpc.handle("ping", (params) => ({ at: Date.now(), echo: params ?? null }));
rpc.handle("status", () => host?.status() ?? []);
rpc.handle("bisect", (params) => {
  if (!host) throw new RpcError("not-ready", "the plugin host has not loaded its plugins yet");
  return host.bisect(params?.off);
});
rpc.handle("proxy", (params) => {
  proxyFetch.setConfig(params ?? null);
  return true;
});
rpc.handle("locale", (params) => {
  if (host) host.locale.set(params?.locale);
  return host?.locale.current() ?? "zh-CN";
});
rpc.handle("power", (params) => {
  if (host) host.setPowerPolicy(params ?? null);
  return true;
});
rpc.handle("service.call", async (params) => {
  if (!host) throw new RpcError("not-ready", "the plugin host has not loaded its plugins yet");
  try {
    return await host.serviceHub.windowCall("service.call", params, "kernel");
  } catch (error) {
    throw toRpcError(error);
  }
});
rpc.handle("stop", () => {
  setImmediate(() => stop(0));
  return true;
});

try {
  let initialSnapshots = null;
  if (values.tier === "restricted" || values.tier === "process") {
    link = new PeerLink({
      mode: values.tier === "process" ? "process" : "restricted",
      port: values["peer-rpc"] ? 0 : Number(values["peer-port"]),
      rpc: values["peer-rpc"] ? rpc : null,
      proxyPort: values["proxy-port"] ? Number(values["proxy-port"]) : 0,
      token: values["peer-token"] ?? process.env.FUYU_PLUGIN_PEER_TOKEN,
    });
    await link.open();
    link.onClose = () => void stop(3);
    if (values.tier === "process") {
      const hello = await link.call("isolated.hello", {}).catch(() => null);
      link.setRemoteServices(hello?.remoteServices);
      if (values.plugin && hello?.dev) {
        const { forwardConsole } = await import("./dev-log.mjs");
        forwardConsole((id) => id === values.plugin, (record) => void link.call("isolated.console", record).catch(() => null));
      }
      if (values.plugin && hello?.snapshot) initialSnapshots = { [values.plugin]: hello.snapshot };
    } else {
      const hello = await link.call("peer.hello", {}).catch(() => null);
      link.setRemoteServices(hello?.remoteServices);
    }
  }
  const hostRpc =
    values.tier === "process"
      ? (() => {
          const handlers = new Map();
          if (link) link.rpcHandlers = handlers;
          return {
            handle: (m, fn) => (handlers.set(m, fn), rpc.handle(m, fn)),
            call: (m, p) => link.call("rpc.call", { method: m, params: p ?? null }),
            notify: (m, p) => rpc.notify(m, p),
          };
        })()
      : rpc;
  const workerPoolOn = process.env.FUYU_PLUGIN_WORKER_POOL !== "0";
  host = await startHost({
    dir: values.dir,
    config: values.config,
    builtins: values.builtins ?? null,
    appVersion: values["app-version"] ?? null,
    locale: values.locale ?? "zh-CN",
    watch: values.watch || values.dev,
    dev: values.dev,
    safe,
    bisect: values.bisect.filter(Boolean),
    apiNames: values.api,
    tier: values.tier,
    onlyPlugin: values.plugin ?? null,
    enableWorkerPool: workerPoolOn,
    waitForOfficialWorkers: false,
    onProgress: (step) => rpc.notify("starting", { step }),
    remote: link,
    rpc: hostRpc,
    initialSnapshots,
    fetchImpl: proxyFetch.fetch,
    useRealTransport: true,
    upstreamProxy: proxyFetch,
    blockedPorts: () => (windows ? [windows.port] : []),
    resolveExternalToken: (tok) => windows?.resolvePeerToken(tok)?.scope ?? null,
    interceptNet: true,
    strictNet: values.tier === "restricted" || values.tier === "process",
    onLog: (entry) => {
      if (FORWARDED_LOGS.has(entry.type)) rpc.notify("log", entry);
      if (values.tier === "process") void link?.call("isolated.log", { entry }).catch(() => null);
    },
  });
  if (!workerPoolOn && values.tier === "main") {
    const warnEntry = {
      at: Date.now(),
      type: "warn",
      name: "host",
      text: "FUYU_PLUGIN_WORKER_POOL=0 is active: worker-thread isolation is off and non-restricted plugins share the main host V8 heap",
    };
    host.logs.push(warnEntry);
    rpc.notify("log", warnEntry);
  }
  for (const item of earlyFaults.splice(0)) {
    host.logs.push(item.entry);
    host.fault(item.plugin, item.error);
  }
  if (link) {
    link.host = host;
    link.syncRemoteServices();
  }
  rpc.notify("starting", { step: "kernel" });
  await host.settle();
  if (link) {
    if (values.tier === "process") {
      for (const ext of host.extensions) {
        ext.attachWindows?.({
          relay: true,
          connected: () => [],
          publish: (name, data) => void link.call("window.publish", { name, data }).catch(() => null),
        });
      }
      host.ctx.clients.onMessage((msg) => void link.call("clients.publish", msg).catch(() => null));
    }
    host.watchStatus(() => void link.report(), USAGE_TICK_MS);
    setInterval(() => void host.sampleMemory(), HOST_TICK_MS).unref();
    await link.report();
    rpc.notify("ready", { protocol: HOST_PROTOCOL, pid: process.pid, node: process.versions.node, plugins: host.status(), safe, configError: host.info().configError, windows: null, tier: values.tier });
  } else {
    await host.netGateway.open();
    const withClientTokens = (entries) => entries.map((entry) => ({ ...entry, token: windows.issuePluginToken(entry.plugin) }));
    windows = await openWindowSocket({
      origins: values.origin.length ? values.origin : WINDOW_ORIGINS,
      includeStack: (plugin) => Boolean(values.dev || (plugin && host.devLog?.isDev(plugin))),
      snapshot: (caller) => {
        if (!caller?.plugin || (caller.shell && !caller.pushed)) void host.activation.forWindow(caller?.window);
        if (caller?.window === "settings") void host.sampleMemory();
        if (caller?.shell) return shellWindowSnapshot(host, windows, caller);
        if (caller?.plugin) {
          return { plugins: [], clients: [], services: host.services(), host: null, locale: host.locale.current() };
        }
        return { plugins: host.status(), clients: withClientTokens(host.clients()), dormantSlots: host.dormantSlots(), slotPoints: host.slotPoints(), services: host.services(), host: host.info(), locale: host.locale.current() };
      },
      onPeerClose: (scope) => host.peer?.gone(scope),
      onSubscriberClose: (subscriber) => host.serviceHub.dropSubscriber(subscriber),
      onCall: (method, params, window, plugin, peer, progress, shell) => {
        if (peer) {
          if (!host.peer) throw Object.assign(new Error("this host does not take a restricted plugin host"), { code: "forbidden" });
          return host.peer.call(method, params, host.serviceHub, peer);
        }
        if (plugin || shell) return boundCall({ host, extensionCall, method, params, window, plugin, shell, progress });
        if (method === "status") return host.status();
        if (method === "host") return host.info();
        if (method === "bisect") return host.bisect(params?.off);
        if (method === "access") return host.access(typeof params?.plugin === "string" ? params.plugin : "");
        if (method === "diag") return host.diagnose(typeof params?.plugin === "string" ? params.plugin : undefined);
        if (method === "devlog.write") return host.devLog?.windowRecords(params?.plugin, window, params?.records) ?? 0;
        if (method === "devlog.read") return host.devLog?.recent(params?.plugin, params?.lines) ?? null;
        if (method === "devlog.clear") return host.devLog?.clear(params?.plugin) ?? false;
        if (method === "dev.reload") {
          if (host.reloadDev(params?.plugin) > 0) return true;
          throw Object.assign(new Error(`${params?.plugin} is not a development plugin with a build to reload`), { code: "not-dev" });
        }
        if (method === "client.wake") {
          const id = typeof params?.plugin === "string" ? params.plugin : "";
          const targetWindow = typeof params?.window === "string" ? params.window : window;
          if (!id) throw Object.assign(new Error("client.wake requires a plugin id"), { code: "bad-params" });
          return host.wakeClient(id, targetWindow);
        }
        if (method === "plugin.call") return host.ctx.clients.call(params?.plugin, params?.method, params?.params, window);
        const handled = extensionCall(method, params, window, null);
        if (handled) return handled.value;
        if (SERVICE_CALLS.includes(method)) return host.serviceHub.windowCall(method, params, window, undefined, progress);
        throw Object.assign(new Error(`no method ${method}`), { code: "no-method" });
      },
    });
    rpc.handle("window.issue", (params) => {
      try {
        return issueShellToken(host, windows, params);
      } catch (error) {
        throw toRpcError(error);
      }
    });
    const syncRosters = attachMainTierRpc({ rpc, host, windows, RpcError, toRpcError });
    let lastConfigError = JSON.stringify(host.info().configError ?? null);
    const syncShells = followShells(windows, host.status());
    host.watchStatus((plugins) => {
      windows.publish("plugins", plugins, { privilegedOnly: true });
      syncShells(plugins);
      const info = host.info();
      const nextConfigError = JSON.stringify(info.configError ?? null);
      if (nextConfigError !== lastConfigError) {
        lastConfigError = nextConfigError;
        windows.publish("host", info, { privilegedOnly: true });
      }
      syncRosters();
    }, USAGE_TICK_MS, () => windows.hasWindow("settings"));
    setInterval(() => {
      if (!windows.hasWindow("settings")) return;
      void host.sampleMemory();
      windows.publish("host", host.info(), { privilegedOnly: true });
    }, HOST_TICK_MS).unref();
    const tellRust = (clients) =>
      rpc.notify("clients", {
        paths: [...new Set(clients.flatMap((entry) => (entry.stylePath ? [entry.path, entry.stylePath] : [entry.path])))],
        roots: host.clientRoots(clients),
        held: host.ctx.clients.heldFolders(),
      });
    let activeClientPlugins = new Set(host.clients().map((entry) => entry.plugin));
    let dormantKey = JSON.stringify(host.dormantSlots());
    let slotPointsKey = JSON.stringify(host.slotPoints());
    host.watchClients((clients) => {
      const nextSlotPoints = host.slotPoints();
      const nextSlotPointsKey = JSON.stringify(nextSlotPoints);
      if (nextSlotPointsKey !== slotPointsKey) {
        slotPointsKey = nextSlotPointsKey;
        windows.publish("slotPoints", nextSlotPoints, { privilegedOnly: true });
      }
      tellRust(clients);
      windows.publish("clients", withClientTokens(clients), { privilegedOnly: true });
      const nextDormant = host.dormantSlots();
      const nextDormantKey = JSON.stringify(nextDormant);
      if (nextDormantKey !== dormantKey) {
        dormantKey = nextDormantKey;
        windows.publish("dormantSlots", nextDormant, { privilegedOnly: true });
      }
      const nextPlugins = new Set(clients.map((entry) => entry.plugin));
      for (const plugin of activeClientPlugins) {
        if (!nextPlugins.has(plugin)) windows.revokePluginToken(plugin);
      }
      activeClientPlugins = nextPlugins;
      windows.refreshShells();
    });
    host.watchServices((services) => windows.publish("services", services));
    host.locale.watch((locale) => windows.publish("locale", { locale }));
    host.serviceHub.attachWindows({
      connected: () => [...windows.subscribers(), ...(host.peer?.rpcSubscribers?.() ?? [])],
      publish: (name, data, options) => {
        windows.publish(name, data, options);
        host.peer?.forwardWindowPublish?.(name, data, options);
      },
    });
    for (const extension of host.extensions) extension.attachWindows?.({ connected: () => windows.windows(), publish: (name, data) => windows.publish(name, data, { privilegedOnly: true }) });
    host.ctx.clients.onMessage((message) => windows.publish("plugin", message, { plugin: message.plugin }));
    tellRust(host.clients());
    rpc.notify("ready", {
      protocol: HOST_PROTOCOL,
      pid: process.pid,
      node: process.versions.node,
      plugins: host.status(),
      safe,
      configError: host.info().configError,
      windows: { port: windows.port, token: windows.token },
      proxyPort: host.netGateway.port,
      tier: host.tier,
      restricted: host.peer ? host.restrictedIds() : [],
      isolated: host.isolated ? host.isolatedIds() : [],
    });
  }
} catch (error) {
  rpc.notify("fatal", { message: String(error?.stack ?? error) });
  await stop(1);
}
