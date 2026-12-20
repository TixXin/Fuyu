import { MOBILE_GATEWAY_PLUGIN } from "@fuyu/plugin-services";

export const DESKTOP_CONTROL_NOT_GRANTED = "DESKTOP_CONTROL_NOT_GRANTED";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
export const GATEWAY_SOURCES = new Set(["market", "dev", "builtin"]);

export function declaredPermissions(entry) {
  const meta = entry.options?.[SOURCE];
  if (Array.isArray(meta?.declared?.permissions)) return meta.declared.permissions;
  return Array.isArray(entry.options?.permissions) ? entry.options.permissions : [];
}

export function mobileGatewayOnly(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId || caller?.window || pluginId !== MOBILE_GATEWAY_PLUGIN) return false;
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  if (!entry || entry.options?.[TIER] === "restricted") return false;
  return GATEWAY_SOURCES.has(entry.options?.[SOURCE]?.source);
}

export async function desktopControlAllowed(ctx, caller) {
  const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : null;
  if (!pluginId || caller?.window) return false;
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === pluginId) : null;
  if (!entry || entry.options?.[TIER] === "restricted") return false;
  if (pluginId === MOBILE_GATEWAY_PLUGIN) return GATEWAY_SOURCES.has(entry.options?.[SOURCE]?.source);
  if (!declaredPermissions(entry).includes("computer:control")) return false;
  const status = await ctx.rust.call("systemControl.grantStatus", { pluginId }).catch(() => null);
  return status?.computer === true;
}
