import { AsyncLocalStorage } from "node:async_hooks";
import { PEER_WINDOW } from "../protocol.mjs";
import { uncurry } from "./primordials.mjs";
import { SOURCE } from "./sources-key.mjs";

const scope = new AsyncLocalStorage();
const scopeRun = uncurry(AsyncLocalStorage.prototype.run);
const scopeStore = uncurry(AsyncLocalStorage.prototype.getStore);

export function startedByUser() {
  return scopeStore(scope) === true;
}

export function runForUser(fn) {
  return scopeRun(scope, true, fn);
}

function isBuiltin(ctx, plugin) {
  const entry = [...(ctx?.loader?.entries() ?? [])].find((item) => item.options.id === plugin);
  return entry?.options[SOURCE]?.source === "builtin";
}

export function runForCaller(ctx, caller, fn) {
  const fromWindow = Boolean(caller?.window) && caller.window !== PEER_WINDOW && !caller.plugin;
  return scopeRun(scope, fromWindow || (startedByUser() && isBuiltin(ctx, caller?.plugin)), fn);
}
