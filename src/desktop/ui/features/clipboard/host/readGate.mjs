import { MOBILE_GATEWAY_PLUGIN } from "@fuyu/plugin-services";
import { SOURCE, TIER, trustedGatewayEntry } from "../../plugin-kernel/host/callerLayer.mjs";
import { pluginGrants } from "./writeGate.mjs";

export const READ_PERMISSION = "clipboard:read";
export const PASTE_PERMISSION = "computer:control";

const PEER_WINDOW = "peer";
const GRANT_FIELDS = { [READ_PERMISSION]: "clipboardRead", [PASTE_PERMISSION]: "computer" };

const entryOf = (ctx, pluginId) => (ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null);

function declaredPermissions(entry) {
  const meta = entry.options?.[SOURCE];
  if (Array.isArray(meta?.declared?.permissions)) return meta.declared.permissions;
  return Array.isArray(entry.options?.permissions) ? entry.options.permissions : [];
}

function gateError(code, message, data) {
  return Object.assign(new Error(message), { code, ...(data ? { data } : {}) });
}

export async function clipboardGrantAccess(ctx, caller, permission) {
  if (caller?.window === PEER_WINDOW) return "restricted";
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId) return "allowed";
  const entry = entryOf(ctx, pluginId);
  if (!entry) return "unknown";
  if (entry.options?.[TIER] === "restricted") return "restricted";
  if (entry.options?.[SOURCE]?.source === "builtin") return "allowed";
  if (pluginId === MOBILE_GATEWAY_PLUGIN && trustedGatewayEntry(entry)) return "allowed";
  if (!declaredPermissions(entry).includes(permission)) return "undeclared";
  const status = await pluginGrants(ctx, pluginId);
  return status?.[GRANT_FIELDS[permission]] === true ? "allowed" : "denied";
}

export async function requireClipboardGrant(ctx, caller, permission, method) {
  const access = await clipboardGrantAccess(ctx, caller, permission);
  if (access === "allowed") return;
  const data = { permission };
  if (access === "undeclared") {
    throw gateError("permission-undeclared", `clipboard/v1 ${method} requires "${permission}" in fuyu.permissions`, data);
  }
  if (access === "denied") {
    throw gateError("forbidden", `clipboard/v1 ${method} needs "${permission}": ask the user to switch it on in this plugin's details in settings`, data);
  }
  if (access === "restricted") {
    throw gateError("forbidden", `a plugin installed by hand cannot use clipboard/v1 ${method}; install it from the market or trust it on the plugins page`, data);
  }
  throw gateError("forbidden", `clipboard/v1 ${method} is only available to registered plugins`, data);
}
