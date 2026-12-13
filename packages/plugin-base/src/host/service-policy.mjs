import { pathToFileURL } from "node:url";
import { ownsService, serviceScope } from "@fuyu/plugin-manifest/names";
import { EXPERIMENTAL_SERVICES, PEER_WINDOW } from "../protocol.mjs";
import { entryOf } from "./owner.mjs";
import { TIER } from "./tiers.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

const REREAD_AFTER_MS = [50, 400];
const OWN_HOST_WINDOWS = new Set(["worker", "process"]);
export const MAIN_ONLY_EXTENSIONS = new Set(["pluginExtensions", "islandSurface", "pluginIntents", "pluginSound"]);

export function selectHostExtensions(extensions, { restricted = false, isSubHost = false } = {}) {
  if (restricted) return [];
  if (isSubHost) return extensions.filter((ext) => !MAIN_ONLY_EXTENSIONS.has(ext.name));
  return extensions;
}

export function networkRulesOf(ctx) {
  return (plugin) => {
    if (!ctx.loader) return null;
    const entry = [...ctx.loader.entries()].find((item) => item.options.id === plugin);
    const meta = entry?.options?.[SOURCE];
    if (!entry || !meta || meta.rejected) return null;
    return meta.declared?.network ?? meta.network ?? [];
  };
}

export function createStatusExtras({ gate, report, services, ctx, commands, http, activation, unloading, devLog, instances, peer, workerPool, isolated = null }) {
  return {
    gate,
    usage: report,
    services: () => services.list(),
    clients: () => ctx.clients.list(),
    unreachableClients: () => ctx.clients.unreachable(),
    undeclaredCommands: (plugin) => commands.undeclaredOf(plugin),
    undeclaredNetwork: (plugin) => http.undeclaredOf(plugin),
    statusExtra: (plugin, state) => {
      const parts = [activation.status(plugin), unloading.status(plugin), devLog?.statusOf(plugin), ...instances.map((i) => i.statusOf?.(plugin, state))].filter(Boolean);
      return parts.length > 0 ? Object.assign({}, ...parts) : null;
    },
    subscribe: (listener) => [
      ...instances.filter((i) => typeof i.watch === "function").map((i) => i.watch(listener)),
      services.watch(listener),
      ...(peer ? [peer.watch(listener)] : []),
      ...(workerPool ? [workerPool.watch(listener)] : []),
      ...(isolated ? [isolated.watch(listener)] : []),
      ctx.clients.watch(listener),
      commands.watch(listener),
      http.watch(listener),
    ],
  };
}

export async function watchConfig(ctx, id) {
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
    pending = REREAD_AFTER_MS.map((ms, index) =>
      setTimeout(() => (index === last ? Promise.resolve(include.refresh()).finally(finish) : include.refresh()), ms),
    );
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

export function hostInfo(startedAt, safe, dev, configError = null) {
  const memory = process.memoryUsage();
  const cpu = process.cpuUsage();
  return {
    pid: process.pid,
    node: process.versions.node,
    startedAt,
    safe,
    dev,
    configError,
    rssBytes: memory.rss,
    heapUsedBytes: memory.heapUsed,
    externalBytes: memory.external,
    arrayBuffersBytes: memory.arrayBuffers,
    cpuMs: Math.round((cpu.user + cpu.system) / 1000),
  };
}

export function installServicePolicy(services, ctx, { restricted = false } = {}) {
  services.allowed = (who, name) => {
    const entry = who.ctx
      ? entryOf(who.ctx)
      : who.plugin && ctx.loader
        ? [...ctx.loader.entries()].find((item) => item.options.id === who.plugin)
        : null;
    const meta = entry?.options?.[SOURCE];
    if (name === "approvals/v1") {
      if (restricted || who.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted") {
        throw serviceError(
          "forbidden",
          "a plugin installed by hand cannot access approvals/v1; install it from the market or trust it on the plugins page",
          { service: name },
        );
      }
      if (who.event) {
        const isBuiltin = meta?.source === "builtin";
        const isAppWindow = Boolean(who.window && !who.plugin);
        if (!isBuiltin && !isAppWindow) {
          const declared = meta?.declared?.permissions ?? entry?.options?.permissions ?? [];
          if (!declared.includes("approvals:read")) {
            throw serviceError("permission-undeclared", 'approvals/v1 requires "approvals:read" in fuyu.permissions', {
              service: name,
              permission: "approvals:read",
            });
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
          throw serviceError("permission-undeclared", 'system-control/v1 requires "system:read" in fuyu.permissions', {
            service: name,
            permission: "system:read",
          });
        }
      }
    }
    if (name === "pointer-monitor/v1") {
      if (restricted || who.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted") {
        throw serviceError(
          "forbidden",
          "a plugin installed by hand cannot access pointer-monitor/v1; install it from the market or trust it on the plugins page",
          { service: name },
        );
      }
      if (who.event) {
        if (who.window && !OWN_HOST_WINDOWS.has(who.window)) {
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
            throw serviceError("permission-undeclared", `pointer-monitor/v1 requires "${needed}" in fuyu.permissions`, {
              service: name,
              permission: needed,
            });
          }
        }
      }
    }
    if (!EXPERIMENTAL_SERVICES.includes(name)) return;
    if (!meta || meta.source === "builtin" || (meta.declared?.experimental ?? []).includes(name)) return;
    throw serviceError("experimental-required", `${name} is experimental; add "${name}" to fuyu.experimental in package.json to use it`, {
      service: name,
    });
  };

  services.mayProvide = (who, name) => {
    const meta = entryOf(who)?.options?.[SOURCE];
    if (!meta?.package || meta.source === "builtin" || ownsService(meta.package, name) || (meta.declared?.replaces ?? []).includes(name)) {
      return;
    }
    const scope = serviceScope(meta.package);
    const rule = scope ? `its services are named ${scope}.<name>/v1` : "only a plugin named @scope/name can provide services";
    throw serviceError(
      "service-scope",
      `${meta.package} cannot provide ${name}: ${rule}; to replace a built-in service, list it in fuyu.replaces`,
      { service: name },
    );
  };
}
