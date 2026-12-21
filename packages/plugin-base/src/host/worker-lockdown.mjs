import module from "node:module";
import { installImportGuard, lockHostInternals } from "./import-guard.mjs";
import { registerHostHooks } from "./module-hooks.mjs";
import { forbiddenLoader, sealCodeLoaders, sealMethod } from "./worker-lockdown-loaders.mjs";

let lockedDown = false;

function forbiddenBuiltin(specifier = "node:inspector") {
  return forbiddenLoader(`access ${String(specifier)}`, { specifier: String(specifier) });
}

function forbiddenBinding(name = "") {
  return forbiddenLoader(`call process.binding(${String(name)})`, { binding: String(name) });
}

export function isBlockedWorkerBuiltin(specifier) {
  if (typeof specifier !== "string" || !specifier) return false;
  const clean = specifier.trim().replace(/[?#].*$/, "");
  const bare = clean.startsWith("node:") ? clean.slice(5) : clean;
  if (bare === "worker_threads") return true;
  return bare === "inspector" || bare.startsWith("inspector/") || bare === "internal" || bare.startsWith("internal/");
}

function neutralizeInspectorObjects(getBuiltin, getBinding) {
  const thrower = function () {
    throw forbiddenBuiltin("node:inspector");
  };
  for (const modName of ["node:inspector", "node:inspector/promises"]) {
    let mod = null;
    try {
      mod = getBuiltin.call(process, modName);
    } catch {}
    if (!mod) continue;
    const proto = mod.Session?.prototype;
    for (const method of ["connectToMainThread", "connect", "post", "disconnect"]) {
      sealMethod(proto, method, thrower);
    }
    for (const fnName of ["open", "waitForDebugger", "url"]) {
      sealMethod(mod, fnName, thrower);
    }
  }
  let binding = null;
  try {
    binding = getBinding.call(process, "inspector");
  } catch {}
  if (!binding) return;
  const bindThrow = function () {
    throw forbiddenBinding("inspector");
  };
  for (const ctor of [binding.MainThreadConnection, binding.Connection]) {
    sealMethod(ctor?.prototype, "dispatch", bindThrow);
    sealMethod(ctor?.prototype, "disconnect", bindThrow);
  }
  for (const key of ["MainThreadConnection", "Connection", "open", "waitForDebugger", "callAndPauseOnStart"]) {
    sealMethod(binding, key, bindThrow);
  }
}

function neutralizeThreads(wt) {
  const thrower = function () {
    throw forbiddenBuiltin("node:worker_threads");
  };
  sealMethod(wt, "parentPort", null);
  sealMethod(wt, "workerData", null);
  for (const key of ["Worker", "BroadcastChannel", "postMessageToThread"]) sealMethod(wt, key, thrower);
  sealMethod(globalThis, "BroadcastChannel", thrower);
}

function sealBuiltinAccess(origGetBuiltin) {
  for (const key of ["binding", "_linkedBinding"]) {
    sealMethod(process, key, function (name) {
      throw forbiddenBinding(name);
    });
  }
  sealMethod(process, "dlopen", function () {
    throw forbiddenLoader("load a native addon (process.dlopen)");
  });
  for (const key of ["_debugProcess", "_debugEnd"]) {
    if (key in process) {
      sealMethod(process, key, function () {
        throw forbiddenLoader(`open a debugger (process.${key})`);
      });
    }
  }
  sealMethod(process, "getBuiltinModule", function (id) {
    if (isBlockedWorkerBuiltin(String(id ?? ""))) throw forbiddenBuiltin(id);
    return origGetBuiltin.call(process, id);
  });
  if (typeof module._load === "function") {
    const origLoad = module._load;
    sealMethod(module, "_load", function (request, parent, isMain) {
      if (isBlockedWorkerBuiltin(String(request ?? ""))) throw forbiddenBuiltin(request);
      return origLoad.call(this, request, parent, isMain);
    });
  }
}

function sealModuleHooks() {
  registerHostHooks({
    resolve(specifier, context, next) {
      if (isBlockedWorkerBuiltin(specifier)) throw forbiddenBuiltin(specifier);
      const result = next(specifier, context);
      if (isBlockedWorkerBuiltin(String(result?.url ?? ""))) throw forbiddenBuiltin(specifier);
      return result;
    },
  });
  installImportGuard();
  lockHostInternals();
  for (const key of ["registerHooks", "register"]) {
    sealMethod(module, key, function () {
      throw forbiddenLoader(`register module hooks (module.${key})`);
    });
  }
}

export function lockdownWorkerChild() {
  if (lockedDown) return null;
  lockedDown = true;

  const origGetBuiltin = process.getBuiltinModule;
  const origBinding = process.binding;
  const wt = origGetBuiltin.call(process, "node:worker_threads");
  const port = wt.parentPort;
  const rawData = wt.workerData && typeof wt.workerData === "object" ? { ...wt.workerData } : {};
  const sharedSlot = rawData.sharedBuffer ? new Int32Array(rawData.sharedBuffer) : null;
  delete rawData.sharedBuffer;
  if (wt.workerData && typeof wt.workerData === "object") {
    try {
      delete wt.workerData.sharedBuffer;
    } catch {}
  }

  neutralizeThreads(wt);
  neutralizeInspectorObjects(origGetBuiltin, origBinding);
  sealBuiltinAccess(origGetBuiltin);
  sealCodeLoaders(origGetBuiltin);
  sealModuleHooks();

  try {
    module.syncBuiltinESMExports();
  } catch {}

  return Object.freeze({ port, bootData: Object.freeze(rawData), sharedSlot });
}
