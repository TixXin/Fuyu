import { PEER_WINDOW } from "../protocol.mjs";
import { BIOMETRICS_TIMEOUT_SECONDS, biometricsV1 } from "../services.mjs";
import { serviceError } from "./services.mjs";

const RUST = {
  available: "pluginKernel.biometricsAvailable",
  authenticate: "pluginKernel.biometricsAuthenticate",
};
const AUTH_TIMEOUT_MS = (BIOMETRICS_TIMEOUT_SECONDS + 5) * 1000;
const MAX_REASON_LENGTH = 200;

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function ownerOf(method, caller) {
  if (caller?.window === PEER_WINDOW) {
    throw serviceError(
      "restricted",
      `biometrics/v1 ${method}: a plugin installed by hand cannot use biometrics/v1; install it from the market or trust it on the plugins page`,
      { service: biometricsV1.name },
    );
  }
  if (caller?.window || typeof caller?.plugin !== "string" || !caller.plugin) {
    throw serviceError("forbidden", `biometrics/v1 ${method}: only a plugin's host part may call biometrics; its window asks its own host part instead`);
  }
  return caller.plugin;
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
  constructor({ services }) {
    this.services = services;
    this.rpc = null;
    this.handle = null;
  }

  install(ctx) {
    this.handle = this.services.provideBuiltin(ctx, biometricsV1, {
      available: (_params, caller) => this.ask("available", ownerOf("available", caller), {}),
      authenticate: (params, caller) => {
        const plugin = ownerOf("authenticate", caller);
        const reason = reasonOf(params);
        const allowDevicePasscode = allowFallbackOf(params);
        return this.ask("authenticate", plugin, { reason, allowDevicePasscode }, AUTH_TIMEOUT_MS);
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
      throw serviceError(code, String(error?.message ?? error).replace(/^biometrics\/v1: /, `biometrics/v1 ${method}: `));
    }
  }
}
