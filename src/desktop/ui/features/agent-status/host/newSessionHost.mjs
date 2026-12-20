import { DESKTOP_CONTROL_NOT_GRANTED, mobileGatewayOnly } from "./desktopControlGate.mjs";

const MAX_PROMPT_BYTES = 32 * 1024;
const EFFORT_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}$/;
const PERMISSION_MODES = new Set(["default", "acceptEdits", "plan"]);
const OPTIONS_FIELDS = new Set(["deviceId"]);
const FORGET_FIELDS = new Set(["deviceId"]);
const LOG_FIELDS = new Set(["deviceId", "limit"]);
const START_FIELDS = new Set(["deviceId", "pairedName", "dirId", "provider", "text", "permissionMode", "effort", "clientId"]);
const NOT_BRIDGE_MESSAGE = "only the phone remote may start new AI sessions";

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);

function badParams(message) {
  return Object.assign(new Error(message), { code: "bad-params" });
}

function forbidden(message) {
  return Object.assign(new Error(message), { code: "forbidden" });
}

function requireString(value, field, maxLen) {
  if (typeof value !== "string") throw badParams(`${field} must be a string`);
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > maxLen) throw badParams(`${field} must be 1-${maxLen} characters`);
  return trimmed;
}

export function normalizeNewSessionOptionsParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => OPTIONS_FIELDS.has(key))) {
    throw badParams("agents.control/v1 newSessionOptions takes { deviceId }");
  }
  return { deviceId: requireString(params.deviceId, "deviceId", 128) };
}

export function normalizeForgetDeviceParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => FORGET_FIELDS.has(key))) {
    throw badParams("agents.control/v1 forgetDevice takes { deviceId }");
  }
  return { deviceId: requireString(params.deviceId, "deviceId", 128) };
}

export function normalizeNewSessionLogParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => LOG_FIELDS.has(key))) {
    throw badParams("agents.control/v1 newSessionLog takes { deviceId, limit? }");
  }
  const deviceId = requireString(params.deviceId, "deviceId", 128);
  let limit = null;
  if (params.limit !== undefined && params.limit !== null) {
    if (!Number.isInteger(params.limit) || params.limit < 1 || params.limit > 50) {
      throw badParams("limit must be an integer between 1 and 50");
    }
    limit = params.limit;
  }
  return { deviceId, limit };
}

export function normalizeStartSessionParams(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => START_FIELDS.has(key))) {
    throw badParams("agents.control/v1 startSession takes { deviceId, pairedName, dirId, provider, text, permissionMode?, effort?, clientId }");
  }
  const deviceId = requireString(params.deviceId, "deviceId", 128);
  const pairedName = typeof params.pairedName === "string" && params.pairedName.trim() ? params.pairedName.trim().slice(0, 64) : "Phone";
  const dirId = requireString(params.dirId, "dirId", 64);
  const provider = requireString(params.provider, "provider", 32);
  const clientId = requireString(params.clientId, "clientId", 64);
  const text = typeof params.text === "string" ? params.text : "";
  if (!text.trim() || Buffer.byteLength(text, "utf8") > MAX_PROMPT_BYTES) {
    throw badParams("text must be non-empty and at most 32 KB");
  }
  let permissionMode = null;
  if (params.permissionMode !== undefined && params.permissionMode !== null) {
    if (!PERMISSION_MODES.has(params.permissionMode)) {
      throw badParams("permissionMode must be default, acceptEdits or plan");
    }
    permissionMode = params.permissionMode;
  }
  let effort = null;
  if (params.effort !== undefined && params.effort !== null) {
    if (typeof params.effort !== "string" || !EFFORT_PATTERN.test(params.effort.trim())) {
      throw badParams("effort must be an ASCII identifier");
    }
    effort = params.effort.trim();
  }
  return { deviceId, pairedName, dirId, provider, text, permissionMode, effort, clientId };
}

export function createNewSessionControlMethods(ctx, callRust) {
  return {
    newSessionOptions: async (params, caller) => {
      const normalized = normalizeNewSessionOptionsParams(params);
      if (!mobileGatewayOnly(ctx, caller)) return { allowed: false };
      return callRust("agents.control.newSessionOptions", normalized);
    },

    startSession: async (params, caller) => {
      const normalized = normalizeStartSessionParams(params);
      if (!mobileGatewayOnly(ctx, caller)) {
        return { accepted: false, errorCode: DESKTOP_CONTROL_NOT_GRANTED, message: NOT_BRIDGE_MESSAGE };
      }
      const result = await callRust("agents.control.startSession", normalized);
      if (result?.accepted === true) {
        return {
          accepted: true,
          provider: result.provider,
          sessionId: result.sessionId,
          ...(result.pending === true ? { pending: true } : {}),
        };
      }
      return {
        accepted: false,
        errorCode: typeof result?.errorCode === "string" && result.errorCode ? result.errorCode : "SPAWN_FAILED",
        ...(typeof result?.message === "string" && result.message ? { message: result.message } : {}),
        ...(typeof result?.retryAfterMs === "number" ? { retryAfterMs: result.retryAfterMs } : {}),
      };
    },

    forgetDevice: async (params, caller) => {
      const normalized = normalizeForgetDeviceParams(params);
      if (!mobileGatewayOnly(ctx, caller)) throw forbidden(NOT_BRIDGE_MESSAGE);
      return callRust("agents.control.forgetMobileDevice", normalized);
    },

    newSessionLog: async (params, caller) => {
      const normalized = normalizeNewSessionLogParams(params);
      if (!mobileGatewayOnly(ctx, caller)) throw forbidden(NOT_BRIDGE_MESSAGE);
      return callRust("agents.control.newSessionLog", normalized);
    },
  };
}
