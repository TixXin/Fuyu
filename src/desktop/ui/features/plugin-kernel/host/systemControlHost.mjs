import { SYSTEM_POWER_ACTIONS, systemControlV1 } from "@fuyu/plugin-services";
import { restrictedOptions } from "../../../../../../packages/plugin-base/src/host/official-option.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const OWN_HOST_TIERS = new Set(["worker", "process"]);
const PEER_WINDOW = "peer";
const EVENT = "systemControl.changed";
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

let lastWatchSeq = 0;
const nextWatchSeq = () => (lastWatchSeq = Math.max(lastWatchSeq + 1, Math.floor((performance.timeOrigin + performance.now()) * 1000)));
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function systemControlError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

export function fromSystemControlRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  const code = PASSED.has(reason) ? reason : reason === "inactive" ? "not-ready" : "failed";
  const data = { reason };
  if (isObject(error?.data?.args)) data.args = error.data.args;
  if (typeof error?.data?.detail === "string") data.detail = error.data.detail;
  return systemControlError(code, String(error?.message ?? error), data);
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || restrictedOptions(entry?.options);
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
    isBuiltin,
    isAppWindow,
    readDeclared: isBuiltin || isAppWindow || declared.includes("system:read"),
    declared: {
      audio: isBuiltin || declared.includes("system:audio"),
      display: isBuiltin || declared.includes("system:display"),
      power: isBuiltin || declared.includes("system:power"),
      apps: isBuiltin || declared.includes("system:apps"),
      radio: isBuiltin || declared.includes("system:radio"),
    },
  };
}

function requireRead(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (!info.readDeclared) {
    throw systemControlError("permission-undeclared", `system-control/v1 ${method} requires "system:read" in fuyu.permissions`);
  }
  return info;
}

function requireWrite(ctx, caller, scope, method) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw systemControlError(
      "forbidden",
      "a plugin installed by hand cannot write via system-control/v1; install it from the market or trust it on the plugins page",
    );
  }
  if (caller?.window || !info.pluginId) {
    throw systemControlError(
      "forbidden",
      `system-control/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`,
    );
  }
  const permission = `system:${scope}`;
  if (!info.declared[scope]) {
    throw systemControlError("permission-undeclared", `system-control/v1 ${method} requires "${permission}" in fuyu.permissions`);
  }
  return info;
}

function normalizeUnitLevel(params, field, method) {
  if (!isObject(params) || typeof params[field] !== "number" || !Number.isFinite(params[field]) || params[field] < 0 || params[field] > 1) {
    throw systemControlError("bad-params", `system-control/v1 ${method} requires { ${field}: 0..1 }`);
  }
  return params[field];
}

export function provideSystemControlService(ctx) {
  const call = (method, params) =>
    ctx.rust.call(`systemControl.${method}`, params).catch((error) => {
      throw fromSystemControlRust(error);
    });

  const heldPowerPlugins = new Set();

  const provider = ctx.services.provide(systemControlV1, {
    permissions: async (_params, caller) => {
      const info = lookupCaller(ctx, caller);
      if (!info.pluginId || info.isRestricted) {
        return {
          readDeclared: info.readDeclared,
          declared: { ...info.declared },
          granted: { audio: false, display: false, power: false, apps: false, radio: false },
        };
      }
      const status = await call("grantStatus", { pluginId: info.pluginId });
      return {
        readDeclared: info.readDeclared,
        declared: { ...info.declared },
        granted: {
          audio: Boolean(info.declared.audio && status?.audio),
          display: Boolean(info.declared.display && status?.display),
          power: Boolean(info.declared.power && status?.power),
          apps: Boolean(info.declared.apps && status?.apps),
          radio: Boolean(info.declared.radio && status?.radio),
        },
      };
    },
    levels: (_params, caller) => {
      requireRead(ctx, caller, "levels");
      return call("levels", null);
    },
    audioOutputs: (_params, caller) => {
      requireRead(ctx, caller, "audioOutputs");
      return call("audioOutputs", null);
    },
    stats: (_params, caller) => {
      requireRead(ctx, caller, "stats");
      return call("stats", null);
    },
    topMemoryApps: (params, caller) => {
      requireRead(ctx, caller, "topMemoryApps");
      let limit = null;
      if (params !== undefined && params !== null) {
        if (!isObject(params)) throw systemControlError("bad-params", "system-control/v1 topMemoryApps takes { limit? }");
        if (params.limit !== undefined) {
          if (!Number.isInteger(params.limit) || params.limit < 1 || params.limit > 20) {
            throw systemControlError("bad-params", "system-control/v1 topMemoryApps limit must be an integer between 1 and 20");
          }
          limit = params.limit;
        }
      }
      return call("topMemoryApps", { limit });
    },
    keepAwakeStatus: (_params, caller) => {
      const info = requireRead(ctx, caller, "keepAwakeStatus");
      return call("keepAwakeStatus", { pluginId: info.pluginId });
    },
    snapshot: (_params, caller) => {
      const info = requireRead(ctx, caller, "snapshot");
      return call("snapshot", { pluginId: info.pluginId });
    },
    setVolume: (params, caller) => {
      const info = requireWrite(ctx, caller, "audio", "setVolume");
      const level = normalizeUnitLevel(params, "level", "setVolume");
      return call("setVolume", { pluginId: info.pluginId, level });
    },
    setMuted: (params, caller) => {
      const info = requireWrite(ctx, caller, "audio", "setMuted");
      if (!isObject(params) || typeof params.muted !== "boolean") {
        throw systemControlError("bad-params", "system-control/v1 setMuted requires { muted: boolean }");
      }
      return call("setMuted", { pluginId: info.pluginId, muted: params.muted });
    },
    setAudioOutput: (params, caller) => {
      const info = requireWrite(ctx, caller, "audio", "setAudioOutput");
      if (!isObject(params) || typeof params.id !== "string" || params.id.trim() === "") {
        throw systemControlError("bad-params", "system-control/v1 setAudioOutput requires a non-empty id");
      }
      return call("setAudioOutput", { pluginId: info.pluginId, id: params.id.trim() });
    },
    setBrightness: (params, caller) => {
      const info = requireWrite(ctx, caller, "display", "setBrightness");
      const level = normalizeUnitLevel(params, "level", "setBrightness");
      return call("setBrightness", { pluginId: info.pluginId, level });
    },
    setKeepAwake: async (params, caller) => {
      const info = requireWrite(ctx, caller, "power", "setKeepAwake");
      if (!isObject(params) || typeof params.active !== "boolean") {
        throw systemControlError("bad-params", "system-control/v1 setKeepAwake requires { active: boolean, keepDisplay?: boolean }");
      }
      if (params.keepDisplay !== undefined && typeof params.keepDisplay !== "boolean") {
        throw systemControlError("bad-params", "system-control/v1 setKeepAwake keepDisplay must be a boolean");
      }
      const result = await call("setKeepAwake", {
        pluginId: info.pluginId,
        active: params.active,
        keepDisplay: params.keepDisplay ?? false,
      });
      if (params.active) heldPowerPlugins.add(info.pluginId);
      else heldPowerPlugins.delete(info.pluginId);
      return result;
    },
    launchApp: (params, caller) => {
      const info = requireWrite(ctx, caller, "apps", "launchApp");
      if (!isObject(params)) {
        throw systemControlError("bad-params", "system-control/v1 launchApp takes { target } or { path }");
      }
      const target = typeof params.target === "string" && params.target.trim() !== "" ? params.target.trim() : null;
      const path = typeof params.path === "string" && params.path.trim() !== "" ? params.path.trim() : null;
      if (Boolean(target) === Boolean(path)) {
        throw systemControlError("bad-params", "system-control/v1 launchApp requires exactly one of target or path");
      }
      return call("launchApp", { pluginId: info.pluginId, target, path });
    },
    displays: (_params, caller) => {
      requireRead(ctx, caller, "displays");
      return call("displays", null);
    },
    radios: (_params, caller) => {
      requireRead(ctx, caller, "radios");
      return call("radios", null);
    },
    power: (params, caller) => {
      const info = requireWrite(ctx, caller, "power", "power");
      if (!isObject(params) || !SYSTEM_POWER_ACTIONS.includes(params.action)) {
        throw systemControlError("bad-params", `system-control/v1 power requires { action: ${SYSTEM_POWER_ACTIONS.join(" | ")} }`);
      }
      return call("power", { pluginId: info.pluginId, action: params.action });
    },
    setRadio: (params, caller) => {
      const info = requireWrite(ctx, caller, "radio", "setRadio");
      const valid = isObject(params) && ["bluetooth", "wifi"].every((field) => params[field] === undefined || typeof params[field] === "boolean");
      if (!valid || (params.bluetooth === undefined && params.wifi === undefined)) {
        throw systemControlError("bad-params", "system-control/v1 setRadio requires { bluetooth?: boolean, wifi?: boolean } with at least one");
      }
      return call("setRadio", { pluginId: info.pluginId, bluetooth: params.bluetooth ?? null, wifi: params.wifi ?? null });
    },
    trimMemoryApps: (_params, caller) => {
      const info = requireWrite(ctx, caller, "apps", "trimMemoryApps");
      return call("trimMemoryApps", { pluginId: info.pluginId });
    },
  });

  if (typeof ctx.on === "function") {
    const releasePower = (id) => {
      if (!heldPowerPlugins.delete(id)) return;
      void ctx.rust.call("systemControl.releasePlugin", { pluginId: id }).catch(() => null);
    };
    ctx.on("internal/status", () => {
      if (heldPowerPlugins.size === 0 || !ctx.loader) return;
      const activeIds = new Set(
        [...ctx.loader.entries()]
          .filter((entry) => (entry.fork || OWN_HOST_TIERS.has(entry.options?.[TIER])) && !entry.options?.disabled && !entry._blocked)
          .map((entry) => entry.options?.id)
          .filter(Boolean),
      );
      for (const id of [...heldPowerPlugins]) {
        if (!activeIds.has(id)) releasePower(id);
      }
    });
    ctx.on("plugin-base/remote-plugin-gone", (id) => releasePower(id));
  }

  let lastWatching = false;
  let watchSeq = 0;
  const tellRust = (watching) => {
    const seq = nextWatchSeq();
    watchSeq = seq;
    return ctx.rust.call("systemControl.watch", { watching, seq }).catch(() => {
      if (watchSeq === seq) lastWatching = null;
    });
  };
  provider.onInterest((events) => {
    const watching = Array.isArray(events) && events.includes("changed");
    if (watching === lastWatching) return;
    lastWatching = watching;
    void tellRust(watching);
  });
  ctx.effect(
    () => () => {
      lastWatching = false;
      for (const id of [...heldPowerPlugins]) {
        void ctx.rust.call("systemControl.releasePlugin", { pluginId: id }).catch(() => null);
      }
      heldPowerPlugins.clear();
      void ctx.rust.call("systemControl.watch", { watching: false, seq: nextWatchSeq() }).catch(() => null);
    },
    "system-control.watch",
  );
  ctx.rust.on(EVENT, (payload) => {
    if (isObject(payload) && typeof payload.kind === "string") {
      provider.emit("changed", payload);
    }
  });
  return provider;
}
