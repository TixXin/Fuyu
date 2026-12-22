import { MOBILE_GATEWAY_PLUGIN } from "@fuyu/plugin-services";
import { trustedGatewayEntry } from "../../plugin-kernel/host/callerLayer.mjs";
import { declaredPermissions } from "./desktopControlGate.mjs";

export const TRANSCRIPT_PERMISSION = "agents:transcript";
const SESSION_RECORDER = "@fuyu/agent-history";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const PEER_WINDOW = "peer";

const entryOf = (ctx, pluginId) => (ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null);

export function isRestrictedCaller(ctx, caller) {
  if (caller?.window === PEER_WINDOW) return true;
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  return Boolean(pluginId && entryOf(ctx, pluginId)?.options?.[TIER] === "restricted");
}

export function erasesRecordedSessions(ctx, caller) {
  if (caller?.plugin !== SESSION_RECORDER) return false;
  const entry = entryOf(ctx, SESSION_RECORDER);
  return !entry || !declaredPermissions(entry).includes(TRANSCRIPT_PERMISSION);
}

export async function transcriptAccess(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (caller?.window === PEER_WINDOW) return "denied";
  if (!pluginId) return "allowed";
  const entry = entryOf(ctx, pluginId);
  if (!entry || entry.options?.[TIER] === "restricted") return "denied";
  const source = entry.options?.[SOURCE]?.source;
  if (source === "builtin") return "allowed";
  if (pluginId === MOBILE_GATEWAY_PLUGIN && trustedGatewayEntry(entry)) return "allowed";
  if (!declaredPermissions(entry).includes(TRANSCRIPT_PERMISSION)) return "undeclared";
  const status = await ctx.rust.call("systemControl.grantStatus", { pluginId }).catch(() => null);
  return status?.transcript === true ? "allowed" : "denied";
}
