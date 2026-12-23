import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { pluginStorageV1 } from "../services.mjs";
import { isPlainObject } from "./config-schema.mjs";
import { pluginId } from "./clients.mjs";
import { dataDirOf } from "./data.mjs";
import { setOwn } from "./object-keys.mjs";
import { installInjectableAccessor } from "./owner.mjs";
import { FILE_DAMAGED, loadPluginData, removePluginData, updatePluginData } from "./plugin-data-file.mjs";
import { serviceError } from "./services.mjs";

export const STORAGE_FILE = "storage.json";
export const MAX_STORAGE_BYTES = 32 * 1024;
export const MAX_STORAGE_KEY_LENGTH = 128;
const VERSION = 1;
const HOST_CALLER = "root";
const OWNED = { owned: true };

function parseRecord(raw) {
  if (!isPlainObject(raw) || (raw.values !== undefined && !isPlainObject(raw.values))) throw new Error("it is not a plugin storage file");
  return { values: raw.values ?? {}, schemaVersion: Number.isInteger(raw.schemaVersion) && raw.schemaVersion >= 0 ? raw.schemaVersion : 0 };
}

function textOf({ values, schemaVersion }) {
  if (Object.keys(values).length === 0 && schemaVersion === 0) return null;
  const payload = schemaVersion > 0 ? { version: VERSION, schemaVersion, values } : { version: VERSION, values };
  return `${JSON.stringify(payload, null, 2)}\n`;
}

function stampOf(file) {
  try {
    const { ino, size, mtimeNs } = statSync(file, { bigint: true });
    return `${ino}:${size}:${mtimeNs}`;
  } catch {
    return null;
  }
}

const isGone = (error) => error?.code === "ENOENT";
const bytesOf = (text) => Buffer.byteLength(text, "utf8");

function jsonOnly(value, path) {
  if (value === null || typeof value === "string" || typeof value === "boolean") return value;
  if (typeof value === "number") {
    if (!Number.isFinite(value)) throw serviceError("bad-value", `ctx.storage: ${path} is not a finite number`);
    return value;
  }
  if (Array.isArray(value)) return value.map((item, index) => jsonOnly(item, `${path}[${index}]`));
  const proto = value !== null && typeof value === "object" ? Object.getPrototypeOf(value) : undefined;
  if (proto === Object.prototype || proto === null) {
    const next = {};
    for (const [field, item] of Object.entries(value)) {
      if (item !== undefined) setOwn(next, field, jsonOnly(item, `${path}.${field}`));
    }
    return next;
  }
  throw serviceError("bad-value", `ctx.storage: ${path} is not JSON (${typeof value})`);
}

function checkKey(key) {
  if (typeof key !== "string" || key.length === 0 || key.length > MAX_STORAGE_KEY_LENGTH) {
    throw serviceError("bad-key", `ctx.storage: a key is a string of 1-${MAX_STORAGE_KEY_LENGTH} characters, not ${JSON.stringify(key)}`);
  }
  return key;
}

function checkSchemaVersion(value) {
  if (value === undefined || value === null) return 0;
  if (!Number.isInteger(value) || value < 0) {
    throw serviceError("bad-params", `ctx.storage: schemaVersion must be a non-negative integer, not ${JSON.stringify(value)}`);
  }
  return value;
}

function storageEntry(id, record) {
  const values = structuredClone(record.values);
  return record.schemaVersion > 0 ? { id, values, schemaVersion: record.schemaVersion } : { id, values };
}

export function cleanValues(values) {
  if (!isPlainObject(values)) throw serviceError("bad-params", "plugin-storage needs values as an object of keys");
  const next = {};
  for (const key of Object.keys(values).sort()) {
    if (values[key] !== undefined) setOwn(next, checkKey(key), jsonOnly(values[key], key));
  }
  const size = bytesOf(JSON.stringify(next));
  if (size > MAX_STORAGE_BYTES) {
    throw serviceError("too-large", `ctx.storage: ${size} bytes is over the ${MAX_STORAGE_BYTES}-byte limit of one plugin's storage; keep large data in files under ctx.dataDir`, { size, limit: MAX_STORAGE_BYTES });
  }
  return next;
}

function scopedPlugin(caller, isPlugin) {
  const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (plugin === null) return null;
  const fromWindow = typeof caller?.window === "string" && caller.window !== "";
  if (!fromWindow && plugin === HOST_CALLER && !isPlugin(plugin)) return null;
  return plugin;
}

export class PluginStorage {
  constructor({ dataRoot, services, usage = null }) {
    this.dataRoot = dataRoot;
    this.services = services;
    this.usage = usage;
    this.ctx = null;
    this.handle = null;
    this.cache = new Map();
    this.listeners = new Map();
  }

  install(ctx) {
    this.ctx = ctx;
    const storage = this;
    const unaccess = installInjectableAccessor(ctx, "storage", function () {
      const caller = this;
      const id = pluginId(caller);
      return Object.freeze({
        get: (key) => {
          const value = storage.read(id)[checkKey(key)];
          return value === undefined ? undefined : structuredClone(value);
        },
        keys: () => Object.keys(storage.read(id)),
        all: () => structuredClone(storage.read(id)),
        set: async (key, value) => {
          storage.patch(id, { [checkKey(key)]: value }, "plugin");
        },
        delete: async (key) => {
          const had = Object.hasOwn(storage.read(id), checkKey(key));
          if (had) storage.patch(id, { [key]: undefined }, "plugin");
          return had;
        },
        clear: async () => {
          storage.clear(id);
        },
        getSchemaVersion: () => storage.readRecord(id).schemaVersion,
        setSchemaVersion: async (version) => storage.setSchemaVersion(id, version),
        onChange: (listener) => storage.onChange(caller, id, listener),
      });
    });
    if (this.services) {
      this.handle = this.services.provideBuiltin(ctx, pluginStorageV1, {
        list: (_params, caller) => {
          this.onlyFuyu("list", caller);
          return this.list();
        },
        get: (params, caller) => {
          const id = this.own("get", params, caller);
          return storageEntry(id, this.readRecord(id));
        },
        replace: (params, caller) => {
          this.onlyFuyu("replace", caller);
          const id = this.idOf(params);
          const values = cleanValues(params?.values);
          const incomingSchemaVersion = checkSchemaVersion(params?.schemaVersion);
          const force = params?.force === true;
          const current = this.readRecord(id);
          if (!force && current.schemaVersion > 0 && incomingSchemaVersion < current.schemaVersion) {
            return {
              id,
              values: structuredClone(current.values),
              schemaVersion: current.schemaVersion,
              rejected: true,
              reason: "schema-version-downgrade",
            };
          }
          const written = this.write(id, () => ({ values, schemaVersion: incomingSchemaVersion }), "sync");
          return incomingSchemaVersion > 0 ? { id, values: written, schemaVersion: incomingSchemaVersion } : { id, values: written };
        },
      });
    }
    return () => {
      void unaccess();
      void this.handle?.dispose();
    };
  }

  scopedPlugin(caller) {
    return scopedPlugin(caller, (id) => [...(this.ctx?.loader?.entries() ?? [])].some((entry) => entry.options.id === id));
  }

  onlyFuyu(method, caller) {
    const plugin = this.scopedPlugin(caller);
    if (plugin !== null) throw serviceError("forbidden", `plugin-storage/v1 ${method}: only the host and Fuyu's own windows reach every plugin's storage, not plugin ${plugin}`, { plugin });
  }

  own(method, params, caller) {
    const id = this.idOf(params);
    const plugin = this.scopedPlugin(caller);
    if (plugin !== null && plugin !== id) throw serviceError("forbidden", `plugin-storage/v1 ${method}: plugin ${plugin} can only reach its own storage, not ${id}`, { plugin, id });
    return id;
  }

  idOf(params) {
    const id = params?.id;
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "plugin-storage needs { id }");
    this.fileOf(id);
    return id;
  }

  fileOf(id) {
    try {
      return join(dataDirOf(this.dataRoot, id), STORAGE_FILE);
    } catch (error) {
      throw serviceError("bad-params", error.message);
    }
  }

  readRecord(id) {
    const file = this.fileOf(id);
    const stamp = stampOf(file);
    const cached = this.cache.get(id);
    if (cached && stamp !== null && cached.stamp === stamp) return cached.record;
    this.cache.delete(id);
    const { value, state } = loadPluginData(file, parseRecord, OWNED);
    const record = value ?? { values: {}, schemaVersion: 0 };
    if (state === "ok" && stamp !== null) this.cache.set(id, { record, stamp });
    return record;
  }

  read(id) {
    return this.readRecord(id).values;
  }

  setSchemaVersion(id, version) {
    const nextVersion = checkSchemaVersion(version);
    this.write(id, () => ({ schemaVersion: nextVersion }), "plugin");
    return nextVersion;
  }

  patch(id, patch, origin) {
    const build = (current) => {
      const next = { ...current.values };
      for (const [key, value] of Object.entries(patch)) {
        if (value === undefined) delete next[key];
        else setOwn(next, key, value);
      }
      return { values: cleanValues(next) };
    };
    return this.write(id, build, origin);
  }

  clear(id) {
    try {
      this.write(id, () => ({ values: {} }), "plugin");
    } catch (error) {
      if (error?.code !== FILE_DAMAGED) throw error;
      removePluginData(this.fileOf(id), parseRecord, OWNED);
      this.cache.delete(id);
      this.notify(id, {}, "plugin");
    }
  }

  write(id, build, origin) {
    let next = null;
    let valuesChanged = false;
    updatePluginData(this.fileOf(id), parseRecord, {
      ...OWNED,
      build: (saved) => {
        const current = saved ?? { values: {}, schemaVersion: 0 };
        next = { ...current, ...build(current) };
        valuesChanged = JSON.stringify(next.values) !== JSON.stringify(current.values);
        return valuesChanged || next.schemaVersion !== current.schemaVersion ? textOf(next) : undefined;
      },
    });
    this.cache.delete(id);
    if (valuesChanged) this.notify(id, next.values, origin);
    return structuredClone(next.values);
  }

  ids() {
    const found = [];
    const has = (dir) => {
      try {
        statSync(join(dir, STORAGE_FILE));
        return true;
      } catch (error) {
        return !isGone(error);
      }
    };
    let top = [];
    try {
      top = readdirSync(this.dataRoot, { withFileTypes: true });
    } catch (error) {
      if (isGone(error)) return found;
      throw error;
    }
    for (const entry of top) {
      if (!entry.isDirectory()) continue;
      if (!entry.name.startsWith("@")) {
        if (has(join(this.dataRoot, entry.name))) found.push(entry.name);
        continue;
      }
      let inner = [];
      try {
        inner = readdirSync(join(this.dataRoot, entry.name), { withFileTypes: true });
      } catch (error) {
        if (isGone(error)) continue;
        throw error;
      }
      for (const child of inner) {
        if (child.isDirectory() && has(join(this.dataRoot, entry.name, child.name))) found.push(`${entry.name}/${child.name}`);
      }
    }
    return found;
  }

  list() {
    const items = [];
    const unreadable = [];
    for (const id of this.ids().sort()) {
      try {
        this.fileOf(id);
      } catch {
        continue;
      }
      try {
        const record = this.readRecord(id);
        if (Object.keys(record.values).length > 0 || record.schemaVersion > 0) items.push(storageEntry(id, record));
      } catch (error) {
        this.ctx?.logger?.("plugin-storage").warn(error);
        unreadable.push(id);
      }
    }
    return unreadable.length > 0 ? { items, unreadable } : { items };
  }

  onChange(ctx, id, listener) {
    if (typeof listener !== "function") throw new TypeError("ctx.storage.onChange needs a listener function");
    const run = this.usage ? this.usage.wrap(id, listener, "ctx.storage.onChange()") : listener;
    return ctx.effect(() => {
      let set = this.listeners.get(id);
      if (!set) this.listeners.set(id, (set = new Set()));
      const hook = { ctx, run, active: true };
      set.add(hook);
      return () => {
        hook.active = false;
        set.delete(hook);
        if (set.size === 0 && this.listeners.get(id) === set) this.listeners.delete(id);
      };
    }, "ctx.storage.onChange()");
  }

  notify(id, values, origin) {
    for (const hook of [...(this.listeners.get(id) ?? [])]) {
      if (!hook.active) continue;
      try {
        hook.run({ values: structuredClone(values), origin });
      } catch (error) {
        hook.ctx.logger.error(error);
      }
    }
    this.handle?.emitOwn("changed", { id, origin }, id);
  }
}
