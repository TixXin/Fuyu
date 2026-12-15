import { PEER_WINDOW } from "../protocol.mjs";
import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "../services.mjs";
import { serviceError } from "./services.mjs";

const PERMISSION = "biometrics:authenticate";
const RUST = {
  permissions: "pluginKernel.biometricsPermissions",
  available: "pluginKernel.biometricsAvailable",
  authenticate: "pluginKernel.biometricsAuthenticate",
};
const AUTH_TIMEOUT_MS = (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000;
const MAX_REASON_LENGTH = 120;

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function restrictedError(method) {
  return serviceError(
    "restricted",
    `biometrics/v1 ${method}: a plugin installed by hand cannot use biometrics/v1; install it from the market or trust it on the plugins page`,
    { service: biometricsV1.name },
  );
}

function ownerOf(method, caller, pluginOf) {
  if (caller?.window === PEER_WINDOW) throw restrictedError(method);
  if (caller?.window || typeof caller?.plugin !== "string" || !caller.plugin) {
    throw serviceError("forbidden", `biometrics/v1 ${method}: only a plugin's host part may call biometrics; its window asks its own host part instead`);
  }
  const info = pluginOf(caller.plugin);
  if (info?.restricted) throw restrictedError(method);
  const declared = Boolean(info?.builtin || (Array.isArray(info?.permissions) && info.permissions.includes(PERMISSION)));
  return { plugin: caller.plugin, info, declared };
}

function pickDisplayName(displayName, locale, fallback) {
  if (typeof displayName === "string" && displayName.trim()) return displayName.trim();
  if (isObject(displayName)) {
    const preferred = locale === "en" ? [displayName.en, displayName["zh-CN"]] : [displayName["zh-CN"], displayName.en];
    for (const candidate of preferred) {
      if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
    }
    for (const candidate of Object.values(displayName)) {
      if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
    }
  }
  return fallback;
}

function reasonOf(params) {
  if (!isObject(params) || typeof params.reason !== "string") {
    throw serviceError("bad-params", "biometrics/v1 authenticate needs { reason: string, allowDevicePasscode?: boolean }");
  }
  const trimmed = params.reason.trim();
  if (!trimmed || [...trimmed].length > MAX_REASON_LENGTH) {
    throw serviceError("bad-params", `biometrics/v1 authenticate reason must be 1-${MAX_REASON_LENGTH} characters`);
  }
  return trimmed;
}

function allowFallbackOf(params) {
  if (params.allowDevicePasscode === undefined) return true;
  if (typeof params.allowDevicePasscode !== "boolean") {
    throw serviceError("bad-params", "biometrics/v1 authenticate allowDevicePasscode must be a boolean");
  }
  return params.allowDevicePasscode;
}

export class PluginBiometrics {
  constructor({ services, pluginOf = () => null, getLocale = () => "zh-CN" }) {
    this.services = services;
    this.pluginOf = pluginOf;
    this.getLocale = getLocale;
    this.rpc = null;
    this.handle = null;
  }

  install(ctx) {
    this.handle = this.services.provideBuiltin(ctx, biometricsV1, {
      permissions: async (_params, caller) => {
        const { plugin, declared } = ownerOf("permissions", caller, this.pluginOf);
        const status = await this.ask("permissions", plugin, {});
        return { declared, granted: declared && status?.granted === true };
      },
      available: (_params, caller) => {
        const { plugin } = ownerOf("available", caller, this.pluginOf);
        return this.ask("available", plugin, {});
      },
      authenticate: (params, caller) => {
        const { plugin, info, declared } = ownerOf("authenticate", caller, this.pluginOf);
        if (!declared) {
          throw serviceError("permission-undeclared", `biometrics/v1 authenticate: add "${PERMISSION}" to fuyu.permissions`, {
            service: biometricsV1.name,
            permission: PERMISSION,
          });
        }
        const reason = reasonOf(params);
        const allowDevicePasscode = allowFallbackOf(params);
        const locale = this.getLocale() === "en" ? "en" : "zh-CN";
        const displayName = pickDisplayName(info?.displayName, locale, plugin);
        return this.ask("authenticate", plugin, { displayName, locale, reason, allowDevicePasscode }, AUTH_TIMEOUT_MS);
      },
    });
    return () => void this.handle?.dispose();
  }

  attach(rpc) {
    this.rpc = rpc;
  }

  async ask(method, plugin, params, timeoutMs) {
    if (!this.rpc) throw serviceError("not-ready", `biometrics/v1 ${method}: the app is not connected`);
    try {
      return await this.rpc.call(RUST[method], { plugin, ...params }, timeoutMs ? { timeoutMs } : undefined);
    } catch (error) {
      const code = typeof error?.code === "string" && error.code ? error.code : "failed";
      const retryAfterMs = error?.data?.retryAfterMs;
      const data = code === "rate-limited" && Number.isSafeInteger(retryAfterMs) && retryAfterMs > 0 ? { retryAfterMs } : undefined;
      throw serviceError(code, String(error?.message ?? error).replace(/^biometrics\/v1: /, `biometrics/v1 ${method}: `), data);
    }
  }
}
