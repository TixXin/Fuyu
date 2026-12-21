import { DRAG_MAX_PATHS, dragV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const PERMISSION = "drag:files";
const PASSED = new Set(["permission-denied", "rate-limited", "forbidden", "bad-params", "timeout"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function dragError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return dragError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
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

export function normalizeDragPaths(params) {
  const paths = isObject(params) && Object.keys(params).every((key) => key === "paths") ? params.paths : undefined;
  if (!Array.isArray(paths) || paths.length < 1 || paths.length > DRAG_MAX_PATHS || paths.some((path) => typeof path !== "string" || path.trim().length === 0)) {
    throw dragError("bad-params", `drag/v1 start takes { paths: string[] } with 1-${DRAG_MAX_PATHS} non-empty file paths`);
  }
  return paths.map((path) => path.trim());
}

function requireDrag(ctx, caller) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw dragError("forbidden", "a plugin installed by hand cannot use drag/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw dragError("forbidden", "drag/v1 start is only available to a plugin's host part; its window asks its own host part instead");
  }
  if (!info.declared) {
    throw dragError("permission-undeclared", `drag/v1 start requires "${PERMISSION}" in fuyu.permissions`, { permission: PERMISSION });
  }
  return info;
}

export function provideDragService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`drag.${method}`, params).catch((error) => {
      throw fromRust(error);
    });

  return ctx.services.provide(dragV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted) return { declared: info.declared, granted: false };
      const status = await call("permissions", { pluginId: info.pluginId, restricted: false });
      return { declared: info.declared, granted: status?.granted === true };
    },
    start: async (params, caller) => {
      const info = requireDrag(ctx, caller);
      const paths = normalizeDragPaths(params);
      const result = await call("start", { pluginId: info.pluginId, restricted: info.isRestricted, paths });
      return { dropped: result?.dropped === true };
    },
  });
}
