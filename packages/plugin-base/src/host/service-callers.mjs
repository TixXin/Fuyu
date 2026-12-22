import { PEER_WINDOW } from "../protocol.mjs";
import { serviceError } from "./service-interest.mjs";
import { TIER, restrictedEntry } from "./tiers.mjs";

function entryOfCaller(ctx, caller) {
  if (!caller?.plugin || !ctx?.loader) return null;
  return [...ctx.loader.entries()].find((entry) => entry.options.id === caller.plugin) ?? null;
}

export function isRestrictedCaller(ctx, caller) {
  if (caller?.window === PEER_WINDOW) return true;
  const options = entryOfCaller(ctx, caller)?.options;
  return Boolean(options && (options[TIER] === "restricted" || restrictedEntry(options)));
}

export function assertMayDrive(ctx, caller, plugin, command) {
  if (caller?.plugin === plugin || !isRestrictedCaller(ctx, caller)) return;
  throw serviceError("forbidden", "a plugin installed by hand can only run its own commands", { plugin, command });
}

export function assertFuyuWindow(caller, what) {
  if (caller && (caller.plugin || !caller.window)) throw serviceError("forbidden", `only Fuyu's own windows can change ${what}`);
}

export function pluginCallerOf(ctx, caller) {
  return caller?.plugin && (caller.window || entryOfCaller(ctx, caller)) ? caller.plugin : null;
}
