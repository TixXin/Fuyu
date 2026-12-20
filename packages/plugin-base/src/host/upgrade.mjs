import { readFileSync } from "node:fs";
import { join } from "node:path";
import { runAs } from "./access.mjs";
import { pruneStaleTempsSync, writeFileAtomicSync } from "./atomic-write.mjs";
import { isPlainObject } from "./config-schema.mjs";
import { fiberEntry } from "./owner.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";
import { INTERNAL } from "./status.mjs";

export const PLUGIN_META_FILE = "plugin-versions.json";
export const UPGRADE_TIMEOUT_MS = 15_000;
const META_VERSION = 1;

function extractHook(rawExports, component) {
  if (typeof rawExports?.onUpgrade === "function") return rawExports.onUpgrade;
  if (typeof component?.onUpgrade === "function") return component.onUpgrade;
  return null;
}

function withTimeout(task, timeoutMs, id, fromVersion, toVersion) {
  let timer = null;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => {
      reject(
        serviceError("timeout", `onUpgrade for ${id} (${fromVersion} -> ${toVersion}) timed out after ${timeoutMs}ms`, {
          id,
          fromVersion,
          toVersion,
          timeoutMs,
        }),
      );
    }, timeoutMs);
    timer.unref?.();
  });
  return Promise.race([Promise.resolve().then(task), timeout]).finally(() => {
    if (timer) clearTimeout(timer);
  });
}

export class PluginUpgrade {
  constructor({ dir, pluginConfig, timeoutMs = UPGRADE_TIMEOUT_MS, persist = true, contextForPlugin = null }) {
    this.file = join(dir, PLUGIN_META_FILE);
    this.pluginConfig = pluginConfig;
    this.timeoutMs = typeof timeoutMs === "number" && timeoutMs > 0 ? timeoutMs : UPGRADE_TIMEOUT_MS;
    this.persist = persist !== false;
    this.contextForPlugin = contextForPlugin;
    this.ctx = null;
    this.hooks = new WeakMap();
    this.inFlight = new Map();
    this.memory = new Map();
  }

  readAll() {
    if (!this.persist) return {};
    try {
      const parsed = JSON.parse(readFileSync(this.file, "utf8"));
      if (isPlainObject(parsed) && isPlainObject(parsed.plugins)) {
        const next = {};
        for (const [id, entry] of Object.entries(parsed.plugins)) {
          if (isPlainObject(entry) && typeof entry.lastRunVersion === "string" && entry.lastRunVersion) {
            next[id] = { lastRunVersion: entry.lastRunVersion, ...(typeof entry.updatedAt === "number" ? { updatedAt: entry.updatedAt } : {}) };
          }
        }
        return next;
      }
    } catch {
      return {};
    }
    return {};
  }

  readLastRunVersion(id) {
    if (typeof id !== "string" || !id) return null;
    return this.readAll()[id]?.lastRunVersion ?? this.memory.get(id) ?? null;
  }

  writeLastRunVersion(id, version) {
    if (typeof id !== "string" || !id) return;
    this.memory.set(id, version);
    if (!this.persist) return;
    try {
      const plugins = this.readAll();
      plugins[id] = { lastRunVersion: version, updatedAt: Date.now() };
      writeFileAtomicSync(this.file, `${JSON.stringify({ version: META_VERSION, plugins }, null, 2)}\n`);
    } catch (error) {
      if (error?.code === "ERR_ACCESS_DENIED" || error?.code === "EACCES" || error?.code === "EPERM" || error?.code === "EROFS") {
        this.ctx?.logger("upgrade").warn(`could not persist ${PLUGIN_META_FILE}: ${error.message}`);
        return;
      }
      throw error;
    }
  }

  install(ctx) {
    this.ctx = ctx;
    if (this.persist) pruneStaleTempsSync(this.file);
    const upgrade = this;
    const loader = ctx.loader;
    const originalUnwrap = loader?.unwrapExports;
    if (loader && typeof originalUnwrap === "function") {
      loader.unwrapExports = function (exports) {
        const component = originalUnwrap.call(this, exports);
        const hook = extractHook(exports, component);
        if (hook && component && (typeof component === "object" || typeof component === "function")) {
          upgrade.hooks.set(component, hook);
          if (typeof component.apply === "function") upgrade.hooks.set(component.apply, hook);
        }
        return component;
      };
    }
    const off = ctx.on("internal/plugin", (fiber) => {
      if (!fiber.uid || !fiber.runtime || fiber._runner.upgraded) return;
      const entry = fiberEntry(fiber);
      const top = entry && fiberEntry(fiber.parent.fiber) !== entry;
      if (!top || INTERNAL.has(entry.options?.name)) return;
      const id = entry.options?.id;
      const version = entry.options?.[SOURCE]?.version;
      if (typeof id !== "string" || !id || typeof version !== "string" || !version) return;
      const runner = fiber._runner;
      const execute = runner.execute;
      runner.upgraded = true;
      runner.execute = function () {
        const step = upgrade.prepare(fiber, id, version);
        if (!step) return execute.call(this);
        return (async function* () {
          await step;
          const effect = execute.call(fiber);
          if (typeof effect === "function") yield effect;
          else if (effect && typeof effect === "object") {
            if ("then" in effect) {
              const resolved = await effect;
              if (typeof resolved === "function") yield resolved;
            } else if (Symbol.iterator in effect) {
              for (const dispose of effect) if (dispose !== undefined) yield dispose;
            } else if (Symbol.asyncIterator in effect) {
              for await (const dispose of effect) if (dispose !== undefined) yield dispose;
            }
          }
        })();
      };
    });
    return () => {
      off();
      if (loader && typeof originalUnwrap === "function") loader.unwrapExports = originalUnwrap;
    };
  }

  prepare(fiber, id, version) {
    const previous = this.readLastRunVersion(id);
    if (previous === null) {
      this.writeLastRunVersion(id, version);
      return null;
    }
    if (previous === version) return null;
    const hook = this.hooks.get(fiber.runtime.callback) ?? null;
    if (!hook) {
      this.writeLastRunVersion(id, version);
      return null;
    }
    return this.runUpgrade(fiber, id, previous, version, hook);
  }

  runUpgrade(fiber, id, fromVersion, toVersion, hook) {
    const key = `${id}@${fromVersion}->${toVersion}`;
    const existing = this.inFlight.get(key);
    if (existing) return existing;
    const task = (async () => {
      const { raw: rawConfig, ignoredKeys } = this.pluginConfig.readRaw({ id });
      const info = { fromVersion, toVersion, rawConfig, ignoredKeys, storage: fiber.ctx.storage };
      const pluginCtx = this.contextForPlugin ? this.contextForPlugin(fiber, fiberEntry(fiber)) : fiber.ctx;
      try {
        await withTimeout(() => runAs(id, () => hook(pluginCtx, info)), this.timeoutMs, id, fromVersion, toVersion);
        this.writeLastRunVersion(id, toVersion);
      } catch (error) {
        this.ctx?.logger("upgrade").error(`plugin ${id} onUpgrade (${fromVersion} -> ${toVersion}) failed`, error);
        throw error;
      } finally {
        if (this.inFlight.get(key) === task) this.inFlight.delete(key);
      }
    })();
    this.inFlight.set(key, task);
    return task;
  }
}
