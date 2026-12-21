import { selectionV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const PERMISSION = "selection:read";
const PASSED = new Set(["permission-denied", "rate-limited", "forbidden", "bad-params", "not-ready", "unsupported", "timeout"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function selectionError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return selectionError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const meta = entry?.options?.[SOURCE] ?? null;
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  return {
    pluginId,
    isRestricted: caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted",
    declared: meta?.source === "builtin" || declared.includes(PERMISSION),
  };
}

function requireHostPlugin(ctx, caller) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw selectionError("forbidden", "a plugin installed by hand cannot read the selection via selection/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw selectionError("forbidden", "selection/v1 get is only available to a plugin's host part; its window asks its own host part instead");
  }
  if (!info.declared) {
    throw selectionError("permission-undeclared", `selection/v1 get requires "${PERMISSION}" in fuyu.permissions`, { permission: PERMISSION });
  }
  return info;
}

export function provideSelectionService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`selection.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  return ctx.services.provide(selectionV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted) return { declared: info.declared, granted: false, osReady: true };
      const status = await call("grantStatus", { pluginId: info.pluginId });
      return { declared: info.declared, granted: status?.granted === true, osReady: status?.osReady !== false };
    },
    get: async (params, caller) => {
      if (params !== undefined && params !== null && (!isObject(params) || (params.fallback !== undefined && typeof params.fallback !== "boolean"))) {
        throw selectionError("bad-params", "selection/v1 get takes { fallback?: boolean }");
      }
      const info = requireHostPlugin(ctx, caller);
      return call("get", { pluginId: info.pluginId, fallback: params?.fallback !== false });
    },
  });
}
