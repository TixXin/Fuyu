import { join } from "node:path";
import { pluginConfigV1 } from "../services.mjs";
import { checkPropertyValue, defaultsOf, isPlainObject, isSecretField, propertiesOf, secretKeysOf, secretNameOf } from "./config-schema.mjs";
import { pluginId } from "./clients.mjs";
import { dataDirOf } from "./data.mjs";
import { installInjectableAccessor } from "./owner.mjs";
import { loadPluginData, removePluginData, updatePluginData } from "./plugin-data-file.mjs";
import { isRustCallerAllowed } from "./rust.mjs";
import { serviceError } from "./services.mjs";
import { SOURCE } from "./sources.mjs";
import { INTERNAL } from "./status.mjs";

export const CONFIG_FILE = "config.json";

const HOST_CALLER = "root";
const ROSTER_OWNER = "updater";
const ESSENTIAL_ONLY = Object.freeze([]);

function parseConfig(raw) {
  if (!isPlainObject(raw)) throw new Error("it is not a JSON object");
  return raw;
}

function scopedPlugin(caller, isPlugin) {
  const plugin = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (plugin === null) return null;
  const fromWindow = typeof caller?.window === "string" && caller.window !== "";
  if (!fromWindow && plugin === HOST_CALLER && !isPlugin(plugin)) return null;
  return plugin;
}

function ownParams(method, params, plugin) {
  if (plugin !== null && params?.id !== plugin) {
    throw serviceError("forbidden", `plugin-config/v1 ${method}: plugin ${plugin} can only reach its own config, not ${String(params?.id)}`, { plugin, id: params?.id ?? null });
  }
  return params;
}

export class PluginConfig {
  constructor({ dataRoot, services, usage = null, secrets = null }) {
    this.dataRoot = dataRoot;
    this.services = services;
    this.usage = usage;
    this.secrets = secrets;
    this.ctx = null;
    this.handle = null;
    this.listeners = new Map();
  }

  install(ctx) {
    this.ctx = ctx;
    const config = this;
    const unaccess = installInjectableAccessor(ctx, "config", function () {
      const caller = this;
      const id = pluginId(caller);
      return Object.freeze({
        get: () => config.get({ id }).values,
        set: async (patch, options) => config.set({ id, values: patch, ...(options?.clearKeys ? { clearKeys: options.clearKeys } : {}) }).values,
        reset: async () => config.reset({ id }).values,
        readRaw: () => {
          const { raw, ignoredKeys } = config.readRaw({ id });
          return { raw, ignoredKeys };
        },
        clearKeys: async (keys) => config.set({ id, values: {}, clearKeys: keys }).values,
        onChange: (listener) => config.onChange(caller, id, listener),
      });
    });
    if (this.services) {
      this.handle = this.services.provideBuiltin(ctx, pluginConfigV1, {
        list: (_params, caller) => {
          const plugin = this.scopedPlugin(caller);
          if (plugin !== null) throw serviceError("forbidden", `plugin-config/v1 list: only the host and Fuyu's own windows list every plugin's config, not plugin ${plugin}`, { plugin });
          return this.list();
        },
        get: (params, caller) => {
          const plugin = this.scopedPlugin(caller);
          if (plugin !== null && !caller.window && plugin === this.rosterOwner()) return this.get(params);
          const entry = this.get(ownParams("get", params, plugin));
          return plugin === null ? this.withStoredSecrets(entry) : this.withSecrets(entry);
        },
        set: (params, caller) => this.withSecrets(this.set(ownParams("set", params, this.scopedPlugin(caller)))),
        reset: (params, caller) => this.withSecrets(this.reset(ownParams("reset", params, this.scopedPlugin(caller)))),
        readRaw: (params, caller) => this.readRaw(ownParams("readRaw", params, this.scopedPlugin(caller))),
        setSecret: (params, caller) => {
          const plugin = this.scopedPlugin(caller);
          if (plugin !== null) throw serviceError("forbidden", `plugin-config/v1 setSecret: only Fuyu's own windows store a secret field, not plugin ${plugin}`, { plugin });
          return this.setSecret(params);
        },
      });
    }
    return () => {
      void unaccess();
      void this.handle?.dispose();
    };
  }

  async storedNames(id) {
    if (!this.secrets) return [];
    try {
      return (await this.secrets.ask("list", id, {}))?.names ?? [];
    } catch {
      return null;
    }
  }

  async withSecrets(entry, stored = null) {
    const keys = secretKeysOf(entry.schema);
    if (keys.length === 0) return entry;
    const names = stored ?? (await this.storedNames(entry.id)) ?? [];
    return { ...entry, secrets: Object.fromEntries(keys.map((key) => [key, names.includes(secretNameOf(key))])) };
  }

  async withStoredSecrets(entry) {
    const names = await this.storedNames(entry.id);
    return { ...(await this.withSecrets(entry, names ?? [])), hasSecrets: names === null || names.length > 0 };
  }

  async setSecret(params = {}) {
    const id = params?.id;
    const key = params?.key;
    this.configFileOf(id);
    const prop = propertiesOf(this.schemaOf(id))[key];
    if (typeof key !== "string" || !isSecretField(prop)) throw serviceError("bad-config", `config "${String(key)}" is not a secret field`, { id, key: key ?? null });
    if (!/^[\w.-]{1,57}$/.test(key)) throw serviceError("bad-config", `secret field "${key}" needs a name of 1-57 letters, digits, ".", "_" or "-"`, { id, key });
    const value = params?.value;
    if (value !== null && typeof value !== "string") throw serviceError("bad-params", "plugin-config.setSecret needs { id, key, value } with a string value or null");
    if (!this.secrets) throw serviceError("not-ready", "plugin-config/v1 setSecret: the credential store is not available");
    if (value === null || value === "") await this.secrets.ask("remove", id, { name: secretNameOf(key) });
    else await this.secrets.ask("set", id, { name: secretNameOf(key), value });
    const entry = this.get({ id });
    this.notify(id, entry.values);
    return this.withSecrets(entry);
  }

  scopedPlugin(caller) {
    return scopedPlugin(caller, (id) => [...(this.ctx?.loader?.entries() ?? [])].some((entry) => entry.options.id === id));
  }

  rosterOwner() {
    const entry = [...(this.ctx?.loader?.entries() ?? [])].find((item) => item.options.id === ROSTER_OWNER);
    return isRustCallerAllowed(entry, ESSENTIAL_ONLY) ? ROSTER_OWNER : null;
  }

  configFileOf(id) {
    if (typeof id !== "string" || !id) throw serviceError("bad-params", "plugin-config needs { id }");
    try {
      return join(dataDirOf(this.dataRoot, id), CONFIG_FILE);
    } catch (error) {
      throw serviceError("bad-params", error.message);
    }
  }

  schemaOf(id) {
    for (const entry of this.ctx?.loader?.entries() ?? []) {
      if (entry.options.id === id) return entry.options[SOURCE]?.configSchema ?? null;
    }
    return null;
  }

  readRawObject(file, schema) {
    return { ...(loadPluginData(file, parseConfig, { owned: schema !== null }).value ?? {}) };
  }

  rawForUpgrade(file, schema) {
    try {
      return this.readRawObject(file, schema);
    } catch (error) {
      if (schema !== null) throw error;
      return {};
    }
  }

  validOverridesFrom(raw, schema) {
    if (!isPlainObject(raw)) return {};
    if (!schema) return { ...raw };
    const props = isPlainObject(schema.properties) ? schema.properties : {};
    const valid = {};
    for (const [key, value] of Object.entries(raw)) {
      if (Object.hasOwn(props, key) && checkPropertyValue(key, value, props[key]) === null) {
        valid[key] = value;
      }
    }
    return valid;
  }

  readValidOverrides(file, schema) {
    return this.validOverridesFrom(this.readRawObject(file, schema), schema);
  }

  ignoredKeysFrom(raw, schema) {
    if (!schema || !isPlainObject(raw)) return [];
    const valid = this.validOverridesFrom(raw, schema);
    return Object.keys(raw).filter((key) => !Object.hasOwn(valid, key));
  }

  ignoredKeys(id) {
    const schema = this.schemaOf(id);
    if (!schema) return [];
    try {
      const file = this.configFileOf(id);
      return this.ignoredKeysFrom(this.readRawObject(file, schema), schema);
    } catch {
      return [];
    }
  }

  readRaw(params = {}) {
    const id = params?.id;
    const file = this.configFileOf(id);
    const schema = this.schemaOf(id);
    const raw = this.rawForUpgrade(file, schema);
    const ignoredKeys = this.ignoredKeysFrom(raw, schema);
    return { id, raw: structuredClone(raw), ignoredKeys };
  }

  list() {
    const items = [];
    const unreadable = [];
    for (const entry of this.ctx?.loader?.entries() ?? []) {
      if (INTERNAL.has(entry.options.name)) continue;
      if (!entry.options[SOURCE]?.configSchema) continue;
      try {
        items.push(this.get({ id: entry.options.id }));
      } catch (error) {
        this.ctx?.logger?.("plugin-config").warn(error);
        unreadable.push(entry.options.id);
      }
    }
    return unreadable.length > 0 ? { items, unreadable } : { items };
  }

  get(params = {}) {
    const id = params?.id;
    const file = this.configFileOf(id);
    const schema = this.schemaOf(id);
    const defaults = defaultsOf(schema);
    const raw = this.readRawObject(file, schema);
    const overrides = this.validOverridesFrom(raw, schema);
    const ignoredKeys = this.ignoredKeysFrom(raw, schema);
    const values = { ...defaults, ...overrides };
    return ignoredKeys.length > 0 ? { id, schema, values, defaults, ignoredKeys } : { id, schema, values, defaults };
  }

  set(params = {}) {
    const id = params?.id;
    const patch = params?.values;
    const clearKeys = params?.clearKeys ?? [];
    const file = this.configFileOf(id);
    if (!isPlainObject(patch)) throw serviceError("bad-params", "plugin-config.set needs { id, values }");
    if (!Array.isArray(clearKeys) || clearKeys.some((key) => typeof key !== "string" || !key)) {
      throw serviceError("bad-params", "plugin-config.set clearKeys must be an array of non-empty strings");
    }
    const schema = this.schemaOf(id);
    if (schema) {
      const props = isPlainObject(schema.properties) ? schema.properties : {};
      for (const [key, value] of Object.entries(patch)) {
        if (value === undefined) continue;
        if (!Object.hasOwn(props, key)) {
          throw serviceError("bad-config", `unknown config key "${key}"`, { id, key });
        }
        const problem = checkPropertyValue(key, value, props[key]);
        if (problem) throw serviceError("bad-config", problem, { id, key });
      }
    }
    const defaults = defaultsOf(schema);
    let nextRaw = {};
    updatePluginData(file, parseConfig, {
      owned: schema !== null,
      build: (saved) => {
        nextRaw = { ...(saved ?? {}) };
        for (const key of clearKeys) delete nextRaw[key];
        for (const [key, value] of Object.entries(patch)) {
          if (value === undefined) delete nextRaw[key];
          else nextRaw[key] = value;
        }
        return `${JSON.stringify(nextRaw, null, 2)}\n`;
      },
    });
    const overrides = this.validOverridesFrom(nextRaw, schema);
    const ignoredKeys = this.ignoredKeysFrom(nextRaw, schema);
    const values = { ...defaults, ...overrides };
    this.notify(id, values);
    return ignoredKeys.length > 0 ? { id, schema, values, defaults, ignoredKeys } : { id, schema, values, defaults };
  }

  reset(params = {}) {
    const id = params?.id;
    const file = this.configFileOf(id);
    const schema = this.schemaOf(id);
    removePluginData(file, parseConfig, { owned: schema !== null });
    const defaults = defaultsOf(schema);
    const values = { ...defaults };
    this.notify(id, values);
    return { id, schema, values, defaults };
  }

  onChange(ctx, id, listener) {
    if (typeof listener !== "function") throw new TypeError("ctx.config.onChange needs a listener function");
    const run = this.usage ? this.usage.wrap(id, listener, "ctx.config.onChange()") : listener;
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
    }, "ctx.config.onChange()");
  }

  notify(id, values) {
    const hooks = this.listeners.get(id);
    if (hooks) {
      for (const hook of [...hooks]) {
        if (!hook.active) continue;
        try {
          hook.run(structuredClone(values));
        } catch (error) {
          hook.ctx.logger.error(error);
        }
      }
    }
    this.handle?.emitOwn("changed", { id, values: structuredClone(values) }, id);
    const owner = this.rosterOwner();
    if (owner !== null && owner !== id) this.handle?.emit("changed", { id, values: structuredClone(values) }, owner);
  }
}
