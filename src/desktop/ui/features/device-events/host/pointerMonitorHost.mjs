import { pointerMonitorV1 } from "@fuyu/plugin-services";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const OWN_HOST_TIERS = new Set(["worker", "process"]);
const PEER_WINDOW = "peer";
const EVENT = "pointerMonitor.event";
const MAX_REGIONS = 8;
const PASSED = new Set([
  "permission-undeclared",
  "permission-denied",
  "rate-limited",
  "forbidden",
  "bad-params",
  "not-ready",
  "timeout",
  "peer-gone",
]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function pointerMonitorError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromPointerMonitorRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "not-ready" : "failed";
  return pointerMonitorError(code, String(error?.message ?? error), { reason });
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  const meta = entry?.options?.[SOURCE] ?? null;
  const isBuiltin = meta?.source === "builtin";
  const declared = Array.isArray(meta?.declared?.permissions)
    ? meta.declared.permissions
    : Array.isArray(entry?.options?.permissions)
      ? entry.options.permissions
      : [];
  return {
    pluginId,
    isRestricted,
    isBuiltin,
    declared: {
      region: isBuiltin || declared.includes("pointer:region"),
      global: isBuiltin || declared.includes("pointer:global"),
    },
  };
}

function requireHostPlugin(ctx, caller, method, requiredScope) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw pointerMonitorError(
      "forbidden",
      "a plugin installed by hand cannot access pointer-monitor/v1; install it from the market or trust it on the plugins page",
    );
  }
  if (caller?.window || !info.pluginId) {
    throw pointerMonitorError(
      "forbidden",
      `pointer-monitor/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`,
    );
  }
  if (requiredScope && !info.declared[requiredScope]) {
    throw pointerMonitorError(
      "permission-undeclared",
      `pointer-monitor/v1 ${method} requires "pointer:${requiredScope}" in fuyu.permissions`,
    );
  }
  return info;
}

function normalizeRegions(params) {
  if (!isObject(params) || !Array.isArray(params.regions)) {
    throw pointerMonitorError("bad-params", "pointer-monitor/v1 setRegions requires { regions: [...] }");
  }
  if (params.regions.length > MAX_REGIONS) {
    throw pointerMonitorError("bad-params", `pointer-monitor/v1 allows at most ${MAX_REGIONS} regions per plugin`);
  }
  return params.regions.map((item) => {
    if (!isObject(item) || typeof item.id !== "string" || item.id.trim() === "") {
      throw pointerMonitorError("bad-params", "each pointer region requires a non-empty id");
    }
    for (const key of ["x", "y", "width", "height"]) {
      if (typeof item[key] !== "number" || !Number.isFinite(item[key])) {
        throw pointerMonitorError("bad-params", `pointer region ${key} must be a finite number`);
      }
    }
    if (item.width <= 0 || item.height <= 0) {
      throw pointerMonitorError("bad-params", "pointer region width and height must be positive");
    }
    const enterDelayMs = item.enterDelayMs === undefined ? null : Math.max(0, Math.round(Number(item.enterDelayMs)));
    const leaveDelayMs = item.leaveDelayMs === undefined ? null : Math.max(0, Math.round(Number(item.leaveDelayMs)));
    if ((enterDelayMs !== null && !Number.isFinite(enterDelayMs)) || (leaveDelayMs !== null && !Number.isFinite(leaveDelayMs))) {
      throw pointerMonitorError("bad-params", "pointer region delays must be finite numbers");
    }
    return {
      id: item.id.trim(),
      x: item.x,
      y: item.y,
      width: item.width,
      height: item.height,
      enterDelayMs,
      leaveDelayMs,
    };
  });
}

export function providePointerMonitorService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`pointerMonitor.${method}`, params).catch((error) => {
      throw fromPointerMonitorRust(error);
    });

  const activePlugins = new Set();

  const provider = ctx.services.provide(pointerMonitorV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted) {
        return {
          declared: { ...info.declared },
          granted: { region: false, global: false },
          osReady: true,
        };
      }
      const status = await call("grantStatus", { pluginId: info.pluginId });
      return {
        declared: { ...info.declared },
        granted: { region: status?.region === true, global: status?.global === true },
        osReady: status?.osReady !== false,
      };
    },
    setRegions: async (params, caller) => {
      const regions = normalizeRegions(params);
      const info = requireHostPlugin(ctx, caller, "setRegions", regions.length > 0 ? "region" : null);
      const result = await call("setRegions", { pluginId: info.pluginId, regions });
      if (regions.length > 0) activePlugins.add(info.pluginId);
      return result;
    },
    subscribe: async (params, caller) => {
      const info = requireHostPlugin(ctx, caller, "subscribe", "global");
      let throttleMs = null;
      if (params !== undefined && params !== null) {
        if (!isObject(params)) {
          throw pointerMonitorError("bad-params", "pointer-monitor/v1 subscribe takes { throttleMs? }");
        }
        if (params.throttleMs !== undefined) {
          if (typeof params.throttleMs !== "number" || !Number.isFinite(params.throttleMs) || params.throttleMs < 1) {
            throw pointerMonitorError("bad-params", "pointer-monitor/v1 throttleMs must be a positive number");
          }
          throttleMs = Math.round(params.throttleMs);
        }
      }
      const result = await call("subscribe", { pluginId: info.pluginId, throttleMs });
      activePlugins.add(info.pluginId);
      return result;
    },
    unsubscribe: async (_params, caller) => {
      const info = requireHostPlugin(ctx, caller, "unsubscribe", null);
      return call("unsubscribe", { pluginId: info.pluginId });
    },
  });

  ctx.rust.on(EVENT, (message) => {
    if (!isObject(message)) return;
    const { pluginId, kind, data } = message;
    if (typeof pluginId !== "string" || !pluginId || typeof kind !== "string") return;
    if (!Object.hasOwn(pointerMonitorV1.events, kind)) return;
    provider.emit(kind, data ?? null, pluginId);
  });

  if (ctx.loader && typeof ctx.on === "function") {
    const releasePlugin = (id) => {
      if (!activePlugins.delete(id)) return;
      void ctx.rust.call("pointerMonitor.releasePlugin", { pluginId: id }).catch(() => null);
    };
    const offDispose = ctx.on("internal/status", () => {
      const liveIds = new Set(
        [...ctx.loader.entries()]
          .filter((entry) => (entry.fork || OWN_HOST_TIERS.has(entry.options?.[TIER])) && !entry.options?.disabled && !entry._blocked)
          .map((entry) => entry.options?.id)
          .filter(Boolean),
      );
      for (const id of [...activePlugins]) {
        if (!liveIds.has(id)) releasePlugin(id);
      }
    });
    const offGone = ctx.on("plugin-base/remote-plugin-gone", (id) => releasePlugin(id));
    if (typeof ctx.effect === "function") {
      ctx.effect(() => () => {
        if (typeof offDispose === "function") offDispose();
        if (typeof offGone === "function") offGone();
      }, "pointer-monitor.release");
    }
  }

  if (typeof ctx.effect === "function") {
    ctx.effect(() => () => {
      for (const id of [...activePlugins]) {
        activePlugins.delete(id);
        void ctx.rust.call("pointerMonitor.releasePlugin", { pluginId: id }).catch(() => null);
      }
    }, "pointer-monitor.cleanup");
  }

  return provider;
}
