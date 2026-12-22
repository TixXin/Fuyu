import { AsyncLocalStorage } from "node:async_hooks";
import { PEER_WINDOW } from "../protocol.mjs";
import { uncurry, weakSetAdd, weakSetHas } from "./primordials.mjs";
import { SOURCE } from "./sources-key.mjs";

const scope = new AsyncLocalStorage();
const scopeRun = uncurry(AsyncLocalStorage.prototype.run);
const scopeStore = uncurry(AsyncLocalStorage.prototype.getStore);
const kernelCallers = new WeakSet();

export function startedByUser() {
  return scopeStore(scope) === true;
}

export function runForUser(fn) {
  return scopeRun(scope, true, fn);
}

export function runUnmarked(fn) {
  return scopeRun(scope, false, fn);
}

export function markKernelCaller(caller) {
  weakSetAdd(kernelCallers, caller);
}

function isBuiltin(ctx, plugin) {
  const entry = [...(ctx?.loader?.entries() ?? [])].find((item) => item.options.id === plugin);
  return entry?.options[SOURCE]?.source === "builtin";
}

export function runForCaller(ctx, caller, fn) {
  const fromWindow = Boolean(caller?.window) && caller.window !== PEER_WINDOW && !caller.plugin && caller.limited !== true;
  const relayed = () => startedByUser() && (weakSetHas(kernelCallers, caller) || isBuiltin(ctx, caller?.plugin));
  return scopeRun(scope, fromWindow || relayed(), fn);
}

export function runChosenBy(ctx, plugin, fn) {
  return scopeRun(scope, startedByUser() && isBuiltin(ctx, plugin), fn);
}
