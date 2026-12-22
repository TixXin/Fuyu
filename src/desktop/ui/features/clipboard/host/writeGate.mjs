import { MOBILE_GATEWAY_PLUGIN } from "@fuyu/plugin-services";
import { SOURCE, TIER, trustedGatewayEntry } from "../../plugin-kernel/host/callerLayer.mjs";

export const WRITE_PERMISSION = "computer:control";
export const MAX_COPY_IMAGE_BYTES = 20 * 1024 * 1024;
export const MAX_ID_LEN = 128;

const MAX_COPY_IMAGE_B64 = Math.ceil(MAX_COPY_IMAGE_BYTES / 3) * 4 + 4;
const COPY_IMAGE_MIMES = new Set(["image/png", "image/jpeg"]);
const COPY_IMAGE_KEYS = new Set(["data", "mime", "width", "height"]);
const FAVORITE_KEYS = new Set(["id", "favorite"]);
const REMOVE_KEYS = new Set(["id"]);

const isObject = (value) => typeof value === "object" && value !== null && !Array.isArray(value);
const whole = (value) => (Number.isFinite(value) && value >= 0 ? value : 0);

function writeError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

function declaredPermissions(entry) {
  const meta = entry.options?.[SOURCE];
  if (Array.isArray(meta?.declared?.permissions)) return meta.declared.permissions;
  return Array.isArray(entry.options?.permissions) ? entry.options.permissions : [];
}

export function pluginGrants(ctx, pluginId) {
  return ctx.rust.call("systemControl.grantStatus", { pluginId }).catch(() => null);
}

export async function clipboardWriteAccess(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId || caller?.window) return "forbidden";
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  if (!entry || entry.options?.[TIER] === "restricted") return "forbidden";
  const meta = entry.options?.[SOURCE] ?? null;
  const source = meta?.source;
  if (source === "builtin") return "allowed";
  if (pluginId === MOBILE_GATEWAY_PLUGIN) {
    return trustedGatewayEntry(entry) ? "allowed" : "forbidden";
  }
  if (source === "manual" && entry.options?.trusted !== true && entry.options?.verified !== true) return "forbidden";
  if (!declaredPermissions(entry).includes(WRITE_PERMISSION)) return "undeclared";
  const status = await pluginGrants(ctx, pluginId);
  return status?.computer === true ? "allowed" : "denied";
}

export async function requireClipboardWriteAccess(ctx, caller, method) {
  const access = await clipboardWriteAccess(ctx, caller);
  if (access === "allowed") return;
  if (access === "undeclared") {
    throw writeError("permission-undeclared", `clipboard/v1 ${method} requires "${WRITE_PERMISSION}" in fuyu.permissions`, { permission: WRITE_PERMISSION });
  }
  if (access === "denied") {
    throw writeError("forbidden", `the user has not granted "${WRITE_PERMISSION}" to this plugin for clipboard/v1 ${method}`, { permission: WRITE_PERMISSION });
  }
  throw writeError("forbidden", `clipboard/v1 ${method} is only available to authorized plugin hosts`);
}

export function windowWriteForbidden(method) {
  return writeError("forbidden", `clipboard/v1 ${method} is only available to authorized plugin hosts`);
}

export function copyImageParamsOf(params) {
  if (!isObject(params) || !Object.keys(params).every((key) => COPY_IMAGE_KEYS.has(key))) {
    throw writeError("bad-params", 'clipboard/v1 copyImage takes { data: string, mime: "image/png" | "image/jpeg", width?: number, height?: number }');
  }
  if (typeof params.data !== "string" || params.data.length === 0 || !COPY_IMAGE_MIMES.has(params.mime)) {
    throw writeError("bad-params", 'clipboard/v1 copyImage requires non-empty base64 data and mime "image/png" or "image/jpeg"');
  }
  if (params.width !== undefined && (!Number.isInteger(params.width) || params.width < 1)) {
    throw writeError("bad-params", "clipboard/v1 copyImage width must be a positive integer");
  }
  if (params.height !== undefined && (!Number.isInteger(params.height) || params.height < 1)) {
    throw writeError("bad-params", "clipboard/v1 copyImage height must be a positive integer");
  }
  if (params.data.length > MAX_COPY_IMAGE_B64) {
    throw writeError("too-large", `clipboard/v1 copyImage data exceeds ${MAX_COPY_IMAGE_BYTES} bytes`);
  }
  return {
    data: params.data,
    mime: params.mime,
    ...(params.width !== undefined ? { width: params.width } : {}),
    ...(params.height !== undefined ? { height: params.height } : {}),
  };
}

export function setFavoriteParamsOf(params) {
  if (
    !isObject(params) ||
    !Object.keys(params).every((key) => FAVORITE_KEYS.has(key)) ||
    typeof params.id !== "string" ||
    params.id.trim() === "" ||
    params.id.length > MAX_ID_LEN ||
    typeof params.favorite !== "boolean"
  ) {
    throw writeError("bad-params", "clipboard/v1 setFavorite takes { id: string, favorite: boolean }");
  }
  return { id: params.id, favorite: params.favorite };
}

export function removeParamsOf(params) {
  if (
    !isObject(params) ||
    !Object.keys(params).every((key) => REMOVE_KEYS.has(key)) ||
    typeof params.id !== "string" ||
    params.id.trim() === "" ||
    params.id.length > MAX_ID_LEN
  ) {
    throw writeError("bad-params", "clipboard/v1 remove takes { id: string }");
  }
  return { id: params.id };
}

export function serviceCopiedImage(answer) {
  if (!isObject(answer) || whole(answer.width) < 1 || whole(answer.height) < 1) {
    throw writeError("failed", "clipboard/v1 copyImage got an invalid answer");
  }
  return {
    ok: true,
    ...(typeof answer.id === "string" && answer.id ? { id: answer.id } : {}),
    width: whole(answer.width),
    height: whole(answer.height),
  };
}
