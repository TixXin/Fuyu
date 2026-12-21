import { settingsKvV1 } from "@fuyu/plugin-services";
import { SOURCE, TIER, isFoundationLayer } from "./callerLayer.mjs";

const PEER_WINDOW = "peer";
const DESKTOP_WIDGETS_KEY = "fuyu-desktop-widgets";
export const MAX_SETTINGS_KV_BYTES = 256 * 1024;
const PASSED = new Set(["permission-denied", "permission-undeclared", "forbidden", "bad-params", "not-ready", "too-large", "timeout"]);

export const SETTINGS_KV_KEY_PERMISSIONS = Object.freeze({
  [DESKTOP_WIDGETS_KEY]: "settings:desktop-widgets",
});

const ALL_KV_PERMISSIONS = Object.freeze(Object.values(SETTINGS_KV_KEY_PERMISSIONS));
const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

export function settingsKvError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data === undefined ? {} : { data }) });
}

function fromRust(error) {
  const reason = typeof error?.code === "string" && error.code ? error.code : "failed";
  return settingsKvError(PASSED.has(reason) ? reason : "failed", String(error?.message ?? error), { reason });
}

function declaredPermissionsOfEntry(entry, sourceSymbol = SOURCE) {
  const meta = entry?.options?.[sourceSymbol] ?? null;
  const raw = meta?.declared?.permissions ?? meta?.permissions ?? entry?.options?.permissions;
  return Array.isArray(raw) ? raw.filter((item) => typeof item === "string") : [];
}

export function authorizeSettingsKvKey(key, declaredPermissions) {
  if (typeof key !== "string" || key.trim() === "") {
    throw settingsKvError("bad-params", "settings.kv/v1 requires a non-empty setting key");
  }
  const normalized = key.trim();
  const required = Object.hasOwn(SETTINGS_KV_KEY_PERMISSIONS, normalized)
    ? SETTINGS_KV_KEY_PERMISSIONS[normalized]
    : null;
  if (!required) {
    throw settingsKvError("forbidden", `settings.kv/v1 does not expose setting key "${normalized}"`, {
      key: normalized,
    });
  }
  if (!Array.isArray(declaredPermissions) || !declaredPermissions.includes(required)) {
    throw settingsKvError(
      "permission-undeclared",
      `settings.kv/v1 key "${normalized}" requires "${required}" in fuyu.permissions`,
      { key: normalized, permission: required },
    );
  }
  return required;
}

export function normalizeSettingsGetParams(params) {
  if (!isObject(params) || !Object.keys(params).every((k) => k === "key") || typeof params.key !== "string" || params.key.trim() === "") {
    throw settingsKvError("bad-params", "settings.kv/v1 get takes { key: string }");
  }
  return { key: params.key.trim() };
}

export function normalizeSettingsCasParams(params) {
  const allowed = ["key", "before", "expectedVersion", "after"];
  if (!isObject(params) || !Object.keys(params).every((k) => allowed.includes(k))) {
    throw settingsKvError("bad-params", "settings.kv/v1 cas takes { key, before?, expectedVersion?, after }");
  }
  if (typeof params.key !== "string" || params.key.trim() === "") {
    throw settingsKvError("bad-params", "settings.kv/v1 cas requires a non-empty key");
  }
  if (typeof params.after !== "string") {
    throw settingsKvError("bad-params", "settings.kv/v1 cas requires { after: string }");
  }
  const byteLength = Buffer.byteLength(params.after, "utf8");
  if (byteLength > MAX_SETTINGS_KV_BYTES) {
    throw settingsKvError(
      "too-large",
      `settings.kv/v1 cas value is ${byteLength} bytes, exceeding the ${MAX_SETTINGS_KV_BYTES}-byte limit`,
      { bytes: byteLength, limit: MAX_SETTINGS_KV_BYTES },
    );
  }
  if (params.before !== undefined && params.before !== null && typeof params.before !== "string") {
    throw settingsKvError("bad-params", "settings.kv/v1 cas before must be string or null");
  }
  if (
    params.expectedVersion !== undefined &&
    params.expectedVersion !== null &&
    (!Number.isInteger(params.expectedVersion) || params.expectedVersion < 0)
  ) {
    throw settingsKvError("bad-params", "settings.kv/v1 cas expectedVersion must be a non-negative integer");
  }
  return {
    key: params.key.trim(),
    before: params.before === undefined ? null : params.before,
    ...(params.expectedVersion !== undefined && params.expectedVersion !== null
      ? { expectedVersion: params.expectedVersion }
      : {}),
    after: params.after,
  };
}

function lookupCaller(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  const entry = pluginId && ctx.loader ? [...ctx.loader.entries()].find((item) => item?.options?.id === pluginId) : null;
  const isRestricted = caller?.window === PEER_WINDOW || entry?.options?.[TIER] === "restricted";
  return {
    pluginId,
    isRestricted,
    isFoundation: !isRestricted && Boolean(entry) && isFoundationLayer(entry.options),
    permissions: declaredPermissionsOfEntry(entry, SOURCE),
  };
}

function requireHostCaller(ctx, caller, method) {
  const info = lookupCaller(ctx, caller);
  if (info.isRestricted) {
    throw settingsKvError("forbidden", "a plugin installed by hand cannot use settings.kv/v1; install it from the market or trust it on the plugins page");
  }
  if (caller?.window || !info.pluginId) {
    throw settingsKvError("forbidden", `settings.kv/v1 ${method} is only available to a plugin's host part; its window asks its own host part instead`);
  }
  return info;
}

function requireFoundationCaller(info, method, key = null) {
  if (!info.isFoundation) {
    throw settingsKvError(
      "forbidden",
      key
        ? `settings.kv/v1 ${method} on "${key}" is restricted to foundation plugins`
        : `settings.kv/v1 ${method} is restricted to foundation plugins`,
      key ? { key } : undefined,
    );
  }
}

export function provideSettingsKvService(ctx) {
  const callRust = (method, params) =>
    ctx.rust.call(method, params).catch((error) => {
      throw fromRust(error);
    });

  const provider = ctx.services.provide(settingsKvV1, {
    keys: async (_params, caller) => {
      const info = requireHostCaller(ctx, caller, "keys");
      if (!ALL_KV_PERMISSIONS.some((perm) => info.permissions.includes(perm))) {
        throw settingsKvError(
          "permission-undeclared",
          `settings.kv/v1 keys requires "${ALL_KV_PERMISSIONS[0]}" in fuyu.permissions`,
          { permission: ALL_KV_PERMISSIONS[0] },
        );
      }
      requireFoundationCaller(info, "keys");
      return {
        keys: Object.entries(SETTINGS_KV_KEY_PERMISSIONS).map(([key, permission]) => ({
          key,
          permission,
          declared: info.permissions.includes(permission),
        })),
      };
    },

    get: async (params, caller) => {
      const info = requireHostCaller(ctx, caller, "get");
      const { key } = normalizeSettingsGetParams(params);
      authorizeSettingsKvKey(key, info.permissions);
      requireFoundationCaller(info, "get", key);
      if (key !== DESKTOP_WIDGETS_KEY) {
        throw settingsKvError("forbidden", `settings.kv/v1 has no reader for setting key "${key}"`, { key });
      }
      const st = await callRust("desktopWidgets.state", null);
      return {
        key,
        raw: typeof st?.raw === "string" ? st.raw : null,
        version: typeof st?.version === "number" ? st.version : 0,
        bootstrapping: st?.bootstrapping === true,
      };
    },

    cas: async (params, caller) => {
      const info = requireHostCaller(ctx, caller, "cas");
      const normalized = normalizeSettingsCasParams(params);
      authorizeSettingsKvKey(normalized.key, info.permissions);
      requireFoundationCaller(info, "cas", normalized.key);
      if (normalized.key !== DESKTOP_WIDGETS_KEY) {
        throw settingsKvError("forbidden", `settings.kv/v1 has no writer for setting key "${normalized.key}"`, {
          key: normalized.key,
        });
      }
      const committed = await callRust("desktopWidgets.mutate", {
        before: normalized.before,
        ...(normalized.expectedVersion !== undefined ? { expectedVersion: normalized.expectedVersion } : {}),
        after: normalized.after,
        settingKey: normalized.key,
      });
      return {
        conflict: committed?.conflict === true,
        raw: typeof committed?.current === "string" ? committed.current : null,
        version: typeof committed?.version === "number" ? committed.version : 0,
      };
    },
  });

  ctx.rust.on("settings.changed", (payload) => {
    const rawKeys = Array.isArray(payload?.keys) ? payload.keys : [];
    const exposed = rawKeys.filter(
      (k) => typeof k === "string" && Object.hasOwn(SETTINGS_KV_KEY_PERMISSIONS, k),
    );
    if (exposed.length === 0 || !ctx?.loader) return;
    for (const entry of ctx.loader.entries()) {
      const pluginId = typeof entry?.options?.id === "string" ? entry.options.id : null;
      if (!pluginId || entry?.options?.[TIER] === "restricted") continue;
      if (!isFoundationLayer(entry.options)) continue;
      const perms = declaredPermissionsOfEntry(entry, SOURCE);
      const allowedKeys = exposed.filter((k) => perms.includes(SETTINGS_KV_KEY_PERMISSIONS[k]));
      if (allowedKeys.length > 0) {
        provider.emitOwn("changed", { keys: allowedKeys }, pluginId);
      }
    }
  });

  return provider;
}
