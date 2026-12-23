import { pluginId } from "../host/clients.mjs";
import { entryOf, installInjectableAccessor } from "../host/owner.mjs";
import { serviceError } from "../host/services.mjs";
import { SOURCE } from "../host/sources.mjs";

export const ACTIVITY_PRESSED = "activityPressed";
const RUST = {
  put: "pluginKernel.activityPut",
  remove: "pluginKernel.activityRemove",
  list: "pluginKernel.activityList",
  clear: "pluginKernel.activityClear",
};
const ENDINGS = ["success", "failed"];

const isObject = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

function checkId(id) {
  if (typeof id !== "string" || id === "") throw serviceError("bad-params", "an activity needs an id: 1-64 letters, digits, '-', '_' or '.'");
  return id;
}

function fieldsOf(method, fields) {
  if (fields === undefined || fields === null) return {};
  if (!isObject(fields)) throw serviceError("bad-params", `activities.${method} takes an object of fields`);
  return { ...fields };
}

function systemIsChinese() {
  try {
    return Intl.DateTimeFormat().resolvedOptions().locale.toLowerCase().startsWith("zh");
  } catch {
    return false;
  }
}

function callerIsChinese(caller) {
  try {
    const current = caller?.locale?.current;
    if (typeof current === "string") return current.toLowerCase().startsWith("zh");
  } catch {
    return systemIsChinese();
  }
  return systemIsChinese();
}

export function displayNameOf(caller, chinese = callerIsChinese(caller)) {
  return displayNameFrom(entryOf(caller)?.options?.[SOURCE]?.displayName, chinese);
}

export function displayNameFrom(name, chinese) {
  if (typeof name === "string") return name || null;
  if (!isObject(name)) return null;
  const picked = chinese ? (name["zh-CN"] ?? name.en) : (name.en ?? name["zh-CN"]);
  return typeof picked === "string" && picked !== "" ? picked.slice(0, 40) : null;
}

export function startBody(fields, name) {
  if (typeof fields.title !== "string" || fields.title.trim() === "") throw serviceError("bad-params", "activities.start needs a title");
  return fields.name === undefined && name ? { ...fields, name } : fields;
}

export function endBody(fields) {
  const state = fields.state ?? "success";
  if (!ENDINGS.includes(state)) throw serviceError("bad-params", "activities.end takes state success or failed");
  const body = { ...fields, state, buttons: [] };
  if (state === "success" && fields.progress === undefined) body.progress = 1;
  return body;
}

export class PluginActivities {
  constructor({ usage = null } = {}) {
    this.rpc = null;
    this.usage = usage;
    this.listeners = new Map();
    this.watched = new WeakSet();
  }

  install(ctx) {
    const activities = this;
    const unaccess = installInjectableAccessor(ctx, "activities", function () {
      const caller = this;
      const put = (method, id, body) => activities.call(caller, "put", { id: checkId(id), activity: body }, method);
      return Object.freeze({
        start: async (id, fields) => put("start", id, startBody(fieldsOf("start", fields), displayNameOf(caller))),
        update: async (id, fields) => put("update", id, fieldsOf("update", fields)),
        end: async (id, fields) => put("end", id, endBody(fieldsOf("end", fields))),
        remove: async (id) =>
          activities.call(caller, "remove", { id: checkId(id) }, "remove").catch((error) => {
            if (error?.code === "not-found") return { removed: false };
            throw error;
          }),
        list: async () => activities.call(caller, "list", {}, "list"),
        onPress: (listener) => activities.onPress(caller, listener),
      });
    });
    return () => void unaccess();
  }

  attach(rpc) {
    this.rpc = rpc;
    rpc.handle(ACTIVITY_PRESSED, (params) => this.deliver(params));
  }

  clearOnStop(caller, plugin) {
    if (!caller.fiber || this.watched.has(caller.fiber)) return;
    this.watched.add(caller.fiber);
    caller.effect(() => () => void this.ask("clear", plugin, {}).catch(() => {}), "activities");
  }

  async call(caller, method, params, label) {
    const plugin = pluginId(caller);
    if (typeof plugin !== "string" || plugin === "") throw serviceError("bad-params", `activities.${label} needs the id of the calling plugin`);
    this.clearOnStop(caller, plugin);
    return this.ask(method, plugin, params, label);
  }

  async ask(method, plugin, params, label = method) {
    if (!this.rpc) throw serviceError("not-ready", `activities.${label}: the island is not connected`);
    try {
      return await this.rpc.call(RUST[method], { plugin, ...params });
    } catch (error) {
      const code = typeof error?.code === "string" && error.code ? error.code : "failed";
      throw serviceError(code, `activities.${label}: ${String(error?.message ?? error)}`);
    }
  }

  onPress(caller, listener) {
    if (typeof listener !== "function") throw new TypeError("ctx.activities.onPress needs a listener function");
    const plugin = pluginId(caller);
    this.clearOnStop(caller, plugin);
    const run = this.usage ? this.usage.wrap(plugin, listener, "ctx.activities.onPress()") : listener;
    return caller.effect(() => {
      const hook = { caller, run };
      const hooks = this.listeners.get(plugin) ?? new Set();
      this.listeners.set(plugin, hooks.add(hook));
      return () => {
        hooks.delete(hook);
        if (!hooks.size && this.listeners.get(plugin) === hooks) this.listeners.delete(plugin);
      };
    }, "ctx.activities.onPress");
  }

  deliver(params) {
    if (!isObject(params) || typeof params.plugin !== "string" || typeof params.id !== "string" || typeof params.button !== "string") return false;
    const hooks = this.listeners.get(params.plugin);
    if (!hooks) return this.forward ? this.forward(params.plugin, params) : false;
    const event = Object.freeze({ id: params.id, button: params.button });
    for (const hook of [...hooks]) {
      try {
        hook.run(event);
      } catch (error) {
        hook.caller.logger("activities").error(error);
      }
    }
    return true;
  }
}
