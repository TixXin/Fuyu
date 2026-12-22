import { actionError } from "./store.mjs";

const MARKET_PLUGIN = "updater";
const MARKET_METHODS = new Set(["save", "remove", "setRevoked"]);
const PLUGIN_METHODS = new Set(["list", "get", "run", "cancel", "secrets", "listSchedules", "save", "remove"]);
const PLUGIN_RUN_SURFACES = new Set(["clipboard", "selection", "search", "island", "hotkey"]);

export function idOf(params, method) {
  if (typeof params?.id !== "string" || params.id === "") throw actionError("bad-params", `actions/v1.${method} needs { id }`);
  return params.id;
}

export function pluginOf(caller) {
  if (!caller || typeof caller !== "object" || !Object.hasOwn(caller, "plugin")) return null;
  return typeof caller.plugin === "string" && caller.plugin !== "" ? caller.plugin : null;
}

export function isLimited(caller) {
  return Boolean(caller) && typeof caller === "object" && Object.hasOwn(caller, "limited") && caller.limited === true;
}

export function assertCaller(method, caller) {
  const plugin = pluginOf(caller);
  if ((plugin === null && !isLimited(caller)) || PLUGIN_METHODS.has(method)) return;
  if (plugin === MARKET_PLUGIN && MARKET_METHODS.has(method)) return;
  throw actionError("forbidden", `actions/v1.${method} only answers Fuyu's own windows, not ${plugin === null ? "a window with limited access" : `the plugin ${plugin}`}`);
}

export function ownedCallerOf(method, caller) {
  const plugin = pluginOf(caller);
  return plugin === MARKET_PLUGIN && MARKET_METHODS.has(method) ? null : plugin;
}

export function guardMethods(methods) {
  return Object.fromEntries(
    Object.entries(methods).map(([method, impl]) => [
      method,
      (params, caller) => {
        assertCaller(method, caller);
        return impl(params, caller);
      },
    ]),
  );
}

export function runOptionsFor(params, caller) {
  const own = params && typeof params === "object" && !Array.isArray(params) ? Object.fromEntries(Object.entries(params)) : {};
  delete own.byUser;
  if (pluginOf(caller) === null && !isLimited(caller)) return { ...own, byUser: true };
  delete own.confirmed;
  if (!PLUGIN_RUN_SURFACES.has(own.surface)) own.surface = "island";
  return own;
}

export function launchMarked(launch, startedByUser) {
  return (id, options) => launch(id, { ...options, byUser: startedByUser() });
}

export function saveFromFor(params, caller) {
  const plugin = pluginOf(caller);
  const from = params && Object.hasOwn(params, "from") ? params.from : undefined;
  if (plugin === null || (plugin === MARKET_PLUGIN && from === "market")) return { from, plugin: null };
  if (from !== undefined) throw actionError("forbidden", `the plugin ${plugin} cannot save an action as coming from ${String(from)}`);
  return { from: undefined, plugin };
}
