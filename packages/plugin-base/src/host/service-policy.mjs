import { pathToFileURL } from "node:url";
import { ownsService, serviceScope } from "@fuyu/plugin-manifest/names";
import { EXPERIMENTAL_SERVICES, PEER_WINDOW } from "../protocol.mjs";
import { currentPlugin } from "./access.mjs";
import { entryOf } from "./owner.mjs";
import {
  RESTRICTED_BLOCKED_SERVICE_SET,
  RESTRICTED_SYSTEM_CONTROL_WRITE_SET,
  isVerifiedOfficialOption,
  layerOf,
  restrictedOptions,
  restrictedServiceError,
  restrictedSystemControlWriteError,
} from "./tiers.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";

const REREAD_AFTER_MS = [50, 400];
const OWN_HOST_WINDOWS = new Set(["worker", "process"]);
export const MAIN_ONLY_EXTENSIONS = new Set(["pluginExtensions", "islandSurface", "pluginIntents", "pluginMacosWidgets", "pluginSound"]);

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

export function createStatusExtras({ gate, report, services, ctx, commands, http, activation, unloading, devLog, instances, peer, workerPool, isolated = null, merge }) {
  return {
    gate,
    merge,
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

const listOf = (value) => (Array.isArray(value) ? value.filter((item) => typeof item === "string") : []);

export function declaredPermissionsOf(entry, meta = entry?.options?.[SOURCE]) {
  return listOf(meta?.declared?.permissions ?? meta?.permissions ?? entry?.options?.permissions);
}

export function declaredExperimentalOf(entry, meta = entry?.options?.[SOURCE]) {
  return listOf(meta?.declared?.experimental ?? meta?.experimental ?? entry?.options?.experimental);
}

export function declaredReplacesOf(entry, meta = entry?.options?.[SOURCE]) {
  return [...new Set([...listOf(meta?.declared?.replaces), ...listOf(meta?.replaces), ...listOf(entry?.options?.replaces)])];
}

export const ESSENTIAL_SERVICE_OWNERS = Object.freeze({
  "fuyu.desktop-widgets/v1": "@fuyu/base-desktop-widgets",
});

export function canOwnEssentialService(options, meta, name) {
  if (!options) return false;
  if (options.kind === "essential" || options.kind === "builtin") return true;
  const expected = Object.hasOwn(ESSENTIAL_SERVICE_OWNERS, name) ? ESSENTIAL_SERVICE_OWNERS[name] : null;
  if (!expected) return false;
  return Boolean(meta?.package === expected && isVerifiedOfficialOption(options));
}

export function installServicePolicy(services, ctx, { restricted = false } = {}) {
  services.allowed = (who, name) => {
    const entry = who.ctx
      ? entryOf(who.ctx)
      : who.plugin && ctx.loader
        ? [...ctx.loader.entries()].find((item) => item.options.id === who.plugin)
        : null;
    const meta = entry?.options?.[SOURCE];
    const restrictedCaller = who.window === PEER_WINDOW || (restricted ? Boolean(who.event) : restrictedOptions(entry?.options));
    if (RESTRICTED_BLOCKED_SERVICE_SET.has(name) && restrictedCaller) throw restrictedServiceError(name);
    if (name === "system-control/v1" && who.method && RESTRICTED_SYSTEM_CONTROL_WRITE_SET.has(who.method) && restrictedCaller) {
      throw restrictedSystemControlWriteError(who.method);
    }
    if (name === "commands/v1" && who.event === "viewUpdated" && restrictedCaller) {
      throw serviceError("forbidden", "a plugin installed by hand cannot listen to viewUpdated, which carries other plugins' command views", { service: name, event: who.event });
    }
    const isAppWindow = Boolean(who.window && !who.plugin);
    if (name === "approvals/v1" && who.event && !isAppWindow) {
      if (!declaredPermissionsOf(entry, meta).includes("approvals:read")) {
        throw serviceError("permission-undeclared", 'approvals/v1 requires "approvals:read" in fuyu.permissions', {
          service: name,
          permission: "approvals:read",
        });
      }
    }
    if (name === "system-control/v1" && who.event && !isAppWindow) {
      if (!declaredPermissionsOf(entry, meta).includes("system:read")) {
        throw serviceError("permission-undeclared", 'system-control/v1 requires "system:read" in fuyu.permissions', {
          service: name,
          permission: "system:read",
        });
      }
    }
    if (name === "pointer-monitor/v1" && who.event) {
      if (who.window && !OWN_HOST_WINDOWS.has(who.window)) {
        throw serviceError("forbidden", "pointer-monitor/v1 events are only available to a plugin's host part", { service: name });
      }
      const declared = declaredPermissionsOf(entry, meta);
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
    if (name === "desktop.canvas/v1" && who.event) {
      if (who.window && !OWN_HOST_WINDOWS.has(who.window)) {
        throw serviceError("forbidden", "desktop.canvas/v1 events are only available to a plugin's host part", { service: name });
      }
      if (!declaredPermissionsOf(entry, meta).includes("desktop:layout")) {
        throw serviceError("permission-undeclared", 'desktop.canvas/v1 requires "desktop:layout" in fuyu.permissions', {
          service: name,
          permission: "desktop:layout",
        });
      }
    }
    if (name === "settings.kv/v1" && who.event) {
      if (who.window && !OWN_HOST_WINDOWS.has(who.window)) {
        throw serviceError("forbidden", "settings.kv/v1 events are only available to a plugin's host part", { service: name });
      }
      if (!declaredPermissionsOf(entry, meta).includes("settings:desktop-widgets")) {
        throw serviceError("permission-undeclared", 'settings.kv/v1 requires "settings:desktop-widgets" in fuyu.permissions', {
          service: name,
          permission: "settings:desktop-widgets",
        });
      }
      const layer = layerOf(entry?.options);
      if (layer !== "essential" && layer !== "foundation") {
        throw serviceError("forbidden", "settings.kv/v1 events are restricted to foundation plugins", { service: name });
      }
    }
    if (!EXPERIMENTAL_SERVICES.includes(name)) return;
    if (!meta || declaredExperimentalOf(entry, meta).includes(name)) return;
    throw serviceError("experimental-required", `${name} is experimental; add "${name}" to fuyu.experimental in package.json to use it`, {
      service: name,
    });
  };

  services.mayProvide = (who, name) => {
    const entry = entryOf(who);
    const active = currentPlugin();
    if (!entry && active) {
      throw serviceError("forbidden", `${active} cannot provide ${name} through the root host context`, { service: name, plugin: active });
    }
    const meta = entry?.options?.[SOURCE];
    if (!meta) return;
    const replaces = services.essential?.has(name) ? [] : declaredReplacesOf(entry, meta);
    if (meta.package) {
      if (ownsService(meta.package, name) || replaces.includes(name)) return;
      const scope = serviceScope(meta.package);
      const rule = scope ? `its services are named ${scope}.<name>/v1` : "only a plugin named @scope/name can provide services";
      throw serviceError(
        "service-scope",
        `${meta.package} cannot provide ${name}: ${rule}; to replace a built-in service, list it in fuyu.replaces`,
        { service: name },
      );
    }
    if (!Array.isArray(meta.provides) && !Array.isArray(meta.replaces)) return;
    if ((meta.provides ?? []).includes(name) || replaces.includes(name)) return;
    const label = entry?.options?.id ?? "plugin";
    throw serviceError(
      "service-scope",
      `${label} cannot provide ${name}: list it in provides or replaces`,
      { service: name },
    );
  };
}
