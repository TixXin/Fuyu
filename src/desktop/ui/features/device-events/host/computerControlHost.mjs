import { COMPUTER_CONTROL_ACTIONS, computerControlV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";
const APP_CALLER = "fuyu.app";
const RUST_CODES = new Set(["STALE_REF", "SCREEN_LOCKED", "RESTRICTED_APP", "NO_PERMISSION", "RATE_LIMITED", "WINDOW_GONE", "UNSUPPORTED", "FAILED"]);
const PASSED = new Set(["permission-undeclared", "forbidden", "bad-params", "not-ready", "timeout", "peer-gone"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const isWindowId = (value) => Number.isSafeInteger(value) && value > 0;

export function computerControlError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromComputerControlRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "FAILED";
  const code = PASSED.has(reason) || RUST_CODES.has(reason) ? reason : reason === "inactive" ? "not-ready" : "FAILED";
  return computerControlError(code, String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  const meta = entry?.options?.[SOURCE] ?? null;
  const isBuiltin = meta?.source === "builtin";
  const isAppWindow = Boolean(caller?.window && !pluginId);
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  return {
    pluginId,
    isRestricted,
    readDeclared: isBuiltin || isAppWindow || declared.includes("computer:read") || declared.includes("computer:control"),
    controlDeclared: declared.includes("computer:control"),
  };
}

function requireRead(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw computerControlError("forbidden", "a plugin installed by hand cannot use computer-control/v1; install it from the market or trust it on the plugins page");
  }
  if (!info.readDeclared) {
    throw computerControlError("permission-undeclared", `computer-control/v1 ${method} requires "computer:read" in fuyu.permissions`);
  }
  return info;
}

function requireControl(ctx, caller, method) {
  const info = requireRead(ctx, caller, method);
  if (caller?.window || !info.pluginId) {
    throw computerControlError("forbidden", `computer-control/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  if (!info.controlDeclared) {
    throw computerControlError("permission-undeclared", `computer-control/v1 ${method} requires "computer:control" in fuyu.permissions`);
  }
  return info;
}

function requireWindowId(params, method) {
  if (!isObject(params) || !isWindowId(params.windowId)) {
    throw computerControlError("bad-params", `computer-control/v1 ${method} requires { windowId: number }`);
  }
  return params.windowId;
}

function optionalInteger(params, field, min, max, method) {
  const value = params[field];
  if (value === undefined) return null;
  if (!Number.isInteger(value) || value < min || value > max) {
    throw computerControlError("bad-params", `computer-control/v1 ${method} ${field} must be an integer between ${min} and ${max}`);
  }
  return value;
}

export function provideComputerControlService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`computerControl.${method}`, params).catch((error) => {
      throw fromComputerControlRust(error);
    });

  return ctx.services.provide(computerControlV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted || !info.controlDeclared) {
        return { readDeclared: info.readDeclared && !info.isRestricted, controlDeclared: info.controlDeclared, controlGranted: false };
      }
      const status = await ctx.rust.call("systemControl.grantStatus", { pluginId: info.pluginId }).catch(() => null);
      return { readDeclared: info.readDeclared, controlDeclared: true, controlGranted: Boolean(status?.computer) };
    },
    listWindows: (_params, caller) => {
      requireRead(ctx, caller, "listWindows");
      return call("listWindows", null);
    },
    snapshot: (params, caller) => {
      const info = requireRead(ctx, caller, "snapshot");
      const windowId = requireWindowId(params, "snapshot");
      const maxDepth = optionalInteger(params, "maxDepth", 1, 24, "snapshot");
      if (params.interactiveOnly !== undefined && typeof params.interactiveOnly !== "boolean") {
        throw computerControlError("bad-params", "computer-control/v1 snapshot interactiveOnly must be a boolean");
      }
      return call("snapshot", { pluginId: info.pluginId ?? APP_CALLER, windowId, maxDepth, interactiveOnly: params.interactiveOnly ?? null });
    },
    captureWindow: (params, caller) => {
      requireRead(ctx, caller, "captureWindow");
      const windowId = requireWindowId(params, "captureWindow");
      return call("captureWindow", {
        windowId,
        maxWidth: optionalInteger(params, "maxWidth", 64, 3840, "captureWindow"),
        quality: optionalInteger(params, "quality", 10, 95, "captureWindow"),
      });
    },
    act: (params, caller) => {
      const info = requireControl(ctx, caller, "act");
      const windowId = requireWindowId(params, "act");
      if (typeof params.generationId !== "string" || !params.generationId || typeof params.ref !== "string" || !params.ref) {
        throw computerControlError("bad-params", "computer-control/v1 act requires { generationId, windowId, ref, action }");
      }
      if (!COMPUTER_CONTROL_ACTIONS.includes(params.action)) {
        throw computerControlError("bad-params", `computer-control/v1 act action must be one of ${COMPUTER_CONTROL_ACTIONS.join(", ")}`);
      }
      if (params.value !== undefined && typeof params.value !== "string") {
        throw computerControlError("bad-params", "computer-control/v1 act value must be a string");
      }
      return call("act", {
        pluginId: info.pluginId,
        restricted: info.isRestricted,
        generationId: params.generationId,
        windowId,
        reference: params.ref,
        action: params.action,
        value: params.value ?? null,
      });
    },
    stop: (_params, caller) => {
      const info = requireRead(ctx, caller, "stop");
      return call("stop", { pluginId: info.pluginId, global: !info.pluginId || info.controlDeclared });
    },
  });
}
