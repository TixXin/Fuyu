import { Context, Service } from "cordis";
import { HostBridge } from "./bridge.mjs";
import { tagPluginError } from "./connection.mjs";
import { createDevLog } from "./dev-log.mjs";
import { APP_CLIENT_SERVICES } from "../app/client.mjs";
import { PluginLocale } from "./locale-service.mjs";
import { Keys } from "./keys-service.mjs";
import { sealService } from "./seal-service.mjs";
import { Slots } from "./slot-service.mjs";

const ORIGINAL = Symbol.for("cordis.original");
const SERVICES_PROXY = new WeakMap();

class PluginServices extends Service {
  constructor(ctx, proxy) {
    super(ctx, "services");
    SERVICES_PROXY.set(this, proxy);
    sealService(this);
  }

  get(definition) {
    const proxy = SERVICES_PROXY.get(this[ORIGINAL] ?? this);
    const client = proxy.get(definition);
    const plugin = this.ctx.fiber.name;
    if (!plugin || !client || typeof client !== "object") return client;
    const wrapped = {};
    for (const [key, value] of Object.entries(client)) {
      if (key === "on" || typeof value !== "function") {
        wrapped[key] = value;
      } else {
        wrapped[key] = (...args) =>
          Promise.resolve(value(...args)).catch((error) => {
            throw tagPluginError(error, plugin);
          });
      }
    }
    return Object.freeze(wrapped);
  }

  list() {
    return SERVICES_PROXY.get(this[ORIGINAL] ?? this).list();
  }

  has(name) {
    return SERVICES_PROXY.get(this[ORIGINAL] ?? this).has(name);
  }

  watch(watcher) {
    const proxy = SERVICES_PROXY.get(this[ORIGINAL] ?? this);
    return this.ctx.effect(() => proxy.watch(watcher), "ctx.services.watch()");
  }
}

Object.freeze(PluginServices.prototype);

export function createLoader(options) {
  const { registry, base, bridge, connectPlugin = null, locale = null, appServices = APP_CLIENT_SERVICES, importModule = (url) => import(/* @vite-ignore */ url), checkFile = defaultCheck, loadStyle = defaultLoadStyle, documentObject = globalThis.document ?? null, onStatus, sendDevLog = null } = options;
  const devLog = sendDevLog ? createDevLog({ base, send: sendDevLog }) : null;
  globalThis.__FUYU_CSS_SCOPE__ = 1;
  const appNames = appServices.map((entry) => entry.name);
  const installApp = (ctx) => appServices.map((entry) => ctx.plugin(entry.service, entry.options(options)));
  const root = new Context();
  const ready = Promise.all([root.plugin(Slots, registry), root.plugin(Keys), ...installApp(root), root.plugin(PluginLocale, locale), bridge ? root.plugin(HostBridge, bridge) : null]);
  const baseInject = bridge ? ["slots", "keys", ...appNames, "locale", "host"] : ["slots", "keys", ...appNames, "locale"];
  const loaded = new Map();
  const status = new Map();

  const report = (id, value) => {
    status.set(id, value);
    onStatus?.(new Map(status));
  };

  async function mountContext(entry) {
    const experimental = Array.isArray(entry.experimental) ? entry.experimental : [];
    const permissions = Array.isArray(entry.permissions) ? entry.permissions : [];
    const hasDeclaredSlotPoints = (entry.slotPoints && typeof entry.slotPoints === "object" && !Array.isArray(entry.slotPoints)) || typeof entry.token === "string";
    const slotPoints = hasDeclaredSlotPoints ? (entry.slotPoints && typeof entry.slotPoints === "object" && !Array.isArray(entry.slotPoints) ? entry.slotPoints : {}) : null;
    const official = entry.official === true;
    const slotOptions = {
      registry,
      experimental,
      permissions,
      slotPoints,
      official,
      owner: entry.plugin,
      onError: (_owner, slotName, error) => {
        devLog?.report(entry, { level: "error", source: "error", text: `slot "${slotName}" onChange listener failed: ${error?.stack ?? error}` });
      },
      onReject: (_owner, error, info) => {
        devLog?.report(entry, { level: "warn", source: "error", text: `slot "${info.slot}" ${info.dropped ? "dropped" : "kept waiting"} "${info.id}": ${error?.message ?? error}` });
      },
    };
    const shared = experimental.length === 0 && permissions.length === 0 && slotPoints === null && !official;
    if (!connectPlugin) {
      if (shared) {
        await ready;
        return { host: root, inject: baseInject, close: null };
      }
      const isolated = new Context();
      const tasks = [isolated.plugin(Slots, slotOptions), isolated.plugin(Keys), ...installApp(isolated), isolated.plugin(PluginLocale, locale), bridge ? isolated.plugin(HostBridge, bridge) : null];
      await Promise.all(tasks);
      return {
        host: isolated,
        inject: baseInject,
        close: async () => {
          await isolated.fiber.dispose();
        },
      };
    }
    const scoped = connectPlugin(entry);
    if (!scoped) {
      if (shared) {
        await ready;
        return { host: root, inject: baseInject, close: null };
      }
      const isolated = new Context();
      const tasks = [isolated.plugin(Slots, slotOptions), isolated.plugin(Keys), ...installApp(isolated), isolated.plugin(PluginLocale, locale), bridge ? isolated.plugin(HostBridge, bridge) : null];
      await Promise.all(tasks);
      return {
        host: isolated,
        inject: baseInject,
        close: async () => {
          await isolated.fiber.dispose();
        },
      };
    }
    const isolated = new Context();
    const tasks = [isolated.plugin(Slots, slotOptions), isolated.plugin(Keys), ...installApp(isolated), isolated.plugin(PluginLocale, locale)];
    const inject = ["slots", "keys", ...appNames, "locale"];
    const pluginBridge = scoped.bridge ?? bridge;
    if (pluginBridge) {
      tasks.push(isolated.plugin(HostBridge, pluginBridge));
      inject.push("host");
    }
    if (scoped.services) {
      tasks.push(isolated.plugin(PluginServices, scoped.services));
      inject.push("services");
    }
    await Promise.all([...tasks, scoped.ready]);
    return {
      host: isolated,
      inject,
      close: async () => {
        await isolated.fiber.dispose();
        scoped.close?.();
      },
    };
  }

  async function syncStyle(record, entry) {
    if (!entry.stylePath) {
      record.styleEl?.remove?.();
      record.styleEl = null;
      return;
    }
    const url = `${base}/${entry.stylePath}?v=${encodeURIComponent(entry.styleVersion ?? entry.version)}`;
    const css = await loadStyle(url);
    if (loaded.get(entry.id) !== record) return;
    if (!documentObject?.head) return;
    if (!record.styleEl) {
      const style = documentObject.createElement("style");
      if (style.dataset) style.dataset.fuyuPlugin = entry.plugin;
      documentObject.head.append(style);
      record.styleEl = style;
    }
    record.styleEl.textContent = css;
  }

  async function load(entry) {
    const url = `${base}/${entry.path}?v=${encodeURIComponent(entry.version)}`;
    report(entry.id, { plugin: entry.plugin, state: "loading" });
    let mounted = null;
    const record = loaded.get(entry.id);
    devLog?.track(entry);
    try {
      await checkFile(url);
      const [module] = await Promise.all([importModule(url), entry.stylePath && record ? syncStyle(record, entry) : null]);
      const plugin = module.default ?? module;
      const apply = typeof plugin === "function" ? plugin : plugin?.apply;
      if (typeof apply !== "function") throw new Error(`${entry.path} does not export a plugin (a function, or an object with apply)`);
      if (loaded.get(entry.id)?.entry !== entry) return;
      mounted = await mountContext(entry);
      if (loaded.get(entry.id)?.entry !== entry) {
        await mounted.close?.();
        return;
      }
      const fiber = mounted.host.plugin({ name: entry.plugin, inject: mounted.inject, apply: (ctx) => apply(ctx) });
      if (record) {
        record.fiber = fiber;
        record.close = mounted.close;
      } else {
        loaded.set(entry.id, { entry, fiber, close: mounted.close, styleEl: null });
      }
      await fiber;
      report(entry.id, { plugin: entry.plugin, state: "running" });
    } catch (error) {
      record?.styleEl?.remove?.();
      if (record) record.styleEl = null;
      await mounted?.close?.();
      devLog?.report(entry, { level: "error", source: "load", text: `${entry.path} did not load: ${error?.stack ?? error}` });
      report(entry.id, { plugin: entry.plugin, state: "failed", error: String(error?.message ?? error) });
    }
  }

  async function unload(id) {
    const current = loaded.get(id);
    loaded.delete(id);
    status.delete(id);
    onStatus?.(new Map(status));
    current?.styleEl?.remove?.();
    await current?.fiber?.dispose();
    await current?.close?.();
    devLog?.untrack(id);
  }

  return {
    async sync(entries) {
      const wanted = new Map(entries.map((entry) => [entry.id, entry]));
      const tasks = [];
      for (const [id, current] of loaded) {
        const next = wanted.get(id);
        const sameExp = JSON.stringify(next?.experimental ?? []) === JSON.stringify(current.entry.experimental ?? []);
        const samePerms = JSON.stringify(next?.permissions ?? []) === JSON.stringify(current.entry.permissions ?? []);
        const sameSlotPoints = JSON.stringify(next?.slotPoints ?? null) === JSON.stringify(current.entry.slotPoints ?? null);
        if (!next || next.version !== current.entry.version || next.path !== current.entry.path || next.token !== current.entry.token || !sameExp || !samePerms || !sameSlotPoints) {
          tasks.push(unload(id));
        } else if (next.stylePath !== current.entry.stylePath || next.styleVersion !== current.entry.styleVersion) {
          current.entry = next;
          tasks.push(
            syncStyle(current, next).catch((error) => {
              devLog?.report(next, { level: "error", source: "load", text: `${next.stylePath} did not load: ${error?.stack ?? error}` });
            }),
          );
        }
      }
      await Promise.all(tasks);
      await Promise.all(
        [...wanted.values()]
          .filter((entry) => !loaded.has(entry.id))
          .map((entry) => {
            loaded.set(entry.id, { entry, fiber: null, close: null, styleEl: null });
            return load(entry);
          }),
      );
    },
    status: () => new Map(status),
    stop: () => Promise.all([...loaded.keys()].map(unload)),
  };
}

async function defaultLoadStyle(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`the stylesheet cannot be loaded (${response.status}): ${url}`);
  return response.text();
}

async function defaultCheck(url) {
  const response = await fetch(url, { method: "HEAD" });
  if (response.ok && /javascript/.test(response.headers.get("content-type") ?? "")) return;
  if (response.status === 404) throw new Error(`the file is missing: ${url}`);
  throw new Error(`the file cannot be loaded as a module (${response.status} ${response.headers.get("content-type") ?? "no type"}): ${url}`);
}
