import { TIER } from "../../plugin-kernel/host/callerLayer.mjs";
import { COMMANDS_SOURCE } from "./commandSource.mjs";
import { searchError } from "./spec.mjs";

const PEER_WINDOW = "peer";
const SEAM_HOSTS = new Set(["host", "search"]);

const textOf = (value) => (typeof value === "string" && value ? value : null);

const pluginOf = (caller) => textOf(caller?.plugin);

export function identityOf(caller) {
  const plugin = pluginOf(caller);
  const window = textOf(caller?.window);
  return { ...(plugin ? { plugin } : {}), ...(window ? { window } : {}) };
}

function isRestricted(ctx, caller) {
  if (caller?.window === PEER_WINDOW) return true;
  const plugin = pluginOf(caller);
  if (!plugin || !ctx.loader) return false;
  return [...ctx.loader.entries()].find((entry) => entry.options?.id === plugin)?.options[TIER] === "restricted";
}

export function requireOwnCommand(ctx, caller, { source, id }) {
  if (source !== COMMANDS_SOURCE || !isRestricted(ctx, caller) || id.startsWith(`${pluginOf(caller)}#`)) return;
  throw searchError("forbidden", "a plugin installed by hand can only run its own commands");
}

const isSeamHost = (owner) => typeof owner !== "string" || SEAM_HOSTS.has(owner);

export const accessSubject = (caller, owner) => (isSeamHost(owner) ? caller : { plugin: owner });

export async function seamOwnerMayUse(source, owner) {
  if (!source.access || isSeamHost(owner)) return true;
  try {
    await source.access({ plugin: owner });
    return true;
  } catch {
    return false;
  }
}
