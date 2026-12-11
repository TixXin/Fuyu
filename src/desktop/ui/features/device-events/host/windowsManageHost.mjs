import { SNAP_LAYOUTS, windowsManageV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const SERVICE = "windows.manage/v1";
const PASSED = new Set([
  "permission-undeclared",
  "permission-denied",
  "rate-limited",
  "forbidden",
  "bad-params",
  "not-ready",
  "not-found",
  "protected",
  "timeout",
  "peer-gone",
]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const isNumber = (value) => typeof value === "number" && Number.isFinite(value);

export function windowsManageError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromWindowsManageRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "not-ready" : "failed";
  return windowsManageError(code, String(error?.message ?? error), { reason });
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
    readDeclared: declared.includes("windows:read"),
    writeDeclared: declared.includes("windows:read") && declared.includes("windows:write"),
  };
}

function requireRead(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (!info.pluginId) {
    throw windowsManageError("forbidden", `${SERVICE} ${method} is only available to plugins`);
  }
  if (info.isRestricted) {
    throw windowsManageError("forbidden", `a plugin installed by hand cannot use ${SERVICE}; install it from the market or trust it on the plugins page`);
  }
  if (!info.readDeclared) {
    throw windowsManageError("permission-undeclared", `${SERVICE} ${method} requires "windows:read" in fuyu.permissions`);
  }
  return info;
}

function requireWrite(ctx, caller, method) {
  const info = requireRead(ctx, caller, method);
  if (caller?.window) {
    throw windowsManageError("forbidden", `${SERVICE} ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!info.writeDeclared) {
    throw windowsManageError("permission-undeclared", `${SERVICE} ${method} requires "windows:write" (with "windows:read") in fuyu.permissions`);
  }
  return info;
}

function requireId(params, method) {
  if (!isObject(params) || typeof params.id !== "string" || !/^\d{1,20}$/.test(params.id)) {
    throw windowsManageError("bad-params", `${SERVICE} ${method} requires { id } from list()`);
  }
  return params.id;
}

function requireNumbers(params, fields, method, min) {
  for (const field of fields) {
    if (!isNumber(params[field]) || (min !== undefined && params[field] < min)) {
      throw windowsManageError("bad-params", `${SERVICE} ${method} ${field} must be a number${min === undefined ? "" : ` of at least ${min}`} in logical pixels`);
    }
  }
}

function checkSnap(params) {
  if (!SNAP_LAYOUTS.includes(params.layout)) {
    throw windowsManageError("bad-params", `${SERVICE} snap layout must be one of ${SNAP_LAYOUTS.join(", ")}`);
  }
  if (params.display !== undefined && (typeof params.display !== "string" || !params.display)) {
    throw windowsManageError("bad-params", `${SERVICE} snap display must be "current", "next", "previous" or a display id`);
  }
}

export function provideWindowsManageService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`windowsManage.${method}`, params).catch((error) => {
      throw fromWindowsManageRust(error);
    });
  const write = (method, params, caller, check) => {
    const info = requireWrite(ctx, caller, method);
    const id = requireId(params, method);
    check?.(params);
    return { pluginId: info.pluginId, restricted: info.isRestricted, id };
  };

  return ctx.services.provide(windowsManageV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      const declared = { read: info.readDeclared, write: info.writeDeclared };
      if (!info.pluginId || info.isRestricted || !info.readDeclared) {
        return { declared, granted: { read: false, write: false }, osReady: false };
      }
      const status = await ctx.rust.call("windowsManage.permissions", { pluginId: info.pluginId }).catch(() => null);
      return {
        declared,
        granted: { read: Boolean(status?.read), write: Boolean(status?.read && status?.write && info.writeDeclared) },
        osReady: Boolean(status?.osReady),
      };
    },
    list: (params, caller) => {
      const info = requireRead(ctx, caller, "list");
      const includeMinimized = isObject(params) ? params.includeMinimized : undefined;
      if (includeMinimized !== undefined && typeof includeMinimized !== "boolean") {
        throw windowsManageError("bad-params", `${SERVICE} list includeMinimized must be a boolean`);
      }
      return call("list", { pluginId: info.pluginId, restricted: info.isRestricted, includeMinimized: includeMinimized ?? false });
    },
    focus: (params, caller) => call("focus", write("focus", params, caller)),
    minimize: (params, caller) => call("minimize", write("minimize", params, caller)),
    move: (params, caller) => {
      const base = write("move", params, caller, (value) => requireNumbers(value, ["x", "y"], "move"));
      return call("move", { ...base, x: params.x, y: params.y });
    },
    resize: (params, caller) => {
      const base = write("resize", params, caller, (value) => requireNumbers(value, ["width", "height"], "resize", 1));
      return call("resize", { ...base, width: params.width, height: params.height });
    },
    snap: (params, caller) => {
      const base = write("snap", params, caller, checkSnap);
      return call("snap", { ...base, layout: params.layout, display: params.display ?? "current" });
    },
  });
}
