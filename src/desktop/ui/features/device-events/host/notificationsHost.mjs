import { NOTIFICATION_MAX_ACTIONS, notificationsV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const SERVICE = "notifications/v1";
const PERMISSION = "notifications:show";
const ACTION_EVENT = "notifications.action";
export const NOTIFICATION_ID = /^[A-Za-z0-9][A-Za-z0-9._:-]{0,63}$/;
export const NOTIFICATION_LIMITS = Object.freeze({ title: 200, body: 1000, actionTitle: 40 });
const PASSED = new Set(["permission-undeclared", "permission-denied", "forbidden", "bad-params", "not-ready", "unsupported", "rate-limited"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function notificationsError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromNotificationsRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return notificationsError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = Array.isArray(meta?.declared?.permissions) ? meta.declared.permissions : Array.isArray(entry?.options?.permissions) ? entry.options.permissions : [];
  return {
    pluginId,
    restricted: caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted",
    declared: meta?.source === "builtin" || declared.includes(PERMISSION),
  };
}

function requireCaller(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (!info.pluginId) throw notificationsError("forbidden", `${SERVICE} ${method} is only available to plugins`);
  if (info.restricted) throw notificationsError("forbidden", `a plugin installed by hand cannot use ${SERVICE}; install it from the market or trust it on the plugins page`);
  if (caller?.window) throw notificationsError("forbidden", `${SERVICE} ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  if (!info.declared) throw notificationsError("permission-undeclared", `${SERVICE} ${method} requires "${PERMISSION}" in fuyu.permissions`);
  return info;
}

function text(value, field, max, required) {
  if (value === undefined && !required) return "";
  if (typeof value !== "string" || (required && value.trim() === "")) throw notificationsError("bad-params", `${SERVICE} show ${field} must be ${required ? "a non-empty" : "a"} string`);
  if ([...value].length > max) throw notificationsError("bad-params", `${SERVICE} show ${field} is longer than ${max} characters`);
  return value;
}

function checkId(value, method) {
  if (typeof value !== "string" || !NOTIFICATION_ID.test(value)) {
    throw notificationsError("bad-params", `${SERVICE} ${method} id must be 1-64 letters, digits, '.', '_', ':' or '-'`);
  }
  return value;
}

export function showParams(params, nextId) {
  if (!isObject(params)) throw notificationsError("bad-params", `${SERVICE} show needs { title, body?, actions?, silent? }`);
  const actions = params.actions ?? [];
  if (!Array.isArray(actions) || actions.length > NOTIFICATION_MAX_ACTIONS) throw notificationsError("bad-params", `${SERVICE} show takes at most ${NOTIFICATION_MAX_ACTIONS} actions`);
  const seen = new Set();
  const buttons = actions.map((action, index) => {
    if (!isObject(action)) throw notificationsError("bad-params", `${SERVICE} show actions[${index}] must be { id, title }`);
    const id = checkId(action.id, "show action");
    if (seen.has(id)) throw notificationsError("bad-params", `${SERVICE} show repeats the action id ${id}`);
    seen.add(id);
    return { id, title: text(action.title, `actions[${index}].title`, NOTIFICATION_LIMITS.actionTitle, true) };
  });
  if (params.silent !== undefined && typeof params.silent !== "boolean") throw notificationsError("bad-params", `${SERVICE} show silent must be a boolean`);
  return {
    id: params.id === undefined ? nextId() : checkId(params.id, "show"),
    title: text(params.title, "title", NOTIFICATION_LIMITS.title, true),
    body: text(params.body, "body", NOTIFICATION_LIMITS.body, false),
    actions: buttons,
    silent: params.silent === true,
  };
}

export function provideNotificationsService(ctx) {
  let counter = 0;
  const nextId = () => `n-${Date.now().toString(36)}-${(counter += 1).toString(36)}`;
  const call = (method, params) =>
    ctx.rust.call(`notifications.${method}`, params).catch((error) => {
      throw fromNotificationsRust(error);
    });
  const provider = ctx.services.provide(notificationsV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.restricted || !info.declared) return { declared: info.declared, granted: false, osReady: false };
      const status = await ctx.rust.call("notifications.permissions", { pluginId: info.pluginId }).catch(() => null);
      return { declared: true, granted: Boolean(status?.granted), osReady: Boolean(status?.osReady) };
    },
    show: (params, caller) => {
      const info = requireCaller(ctx, caller, "show");
      return call("show", { pluginId: info.pluginId, ...showParams(params, nextId) });
    },
    close: (params, caller) => {
      const info = requireCaller(ctx, caller, "close");
      return call("close", { pluginId: info.pluginId, id: checkId(isObject(params) ? params.id : undefined, "close") });
    },
  });
  ctx.rust.on(ACTION_EVENT, (message) => {
    if (!isObject(message) || typeof message.pluginId !== "string" || typeof message.id !== "string") return;
    const action = typeof message.action === "string" && message.action ? message.action : null;
    provider.emitOwn("action", { id: message.id, action, at: typeof message.at === "number" ? message.at : Date.now() }, message.pluginId);
  });
  return provider;
}
