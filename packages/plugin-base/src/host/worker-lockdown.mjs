import module from "node:module";
import { serviceError } from "./service-interest.mjs";

let lockedDown = false;
let cachedBoot = null;

function forbiddenInspector(specifier = "node:inspector") {
  return serviceError("forbidden", `plugin code cannot access ${specifier} in the plugin worker host`, { specifier: String(specifier) });
}

function forbiddenBinding(name = "") {
  return serviceError("forbidden", `plugin code cannot call process.binding(${String(name)}) in the plugin worker host`, { binding: String(name) });
}

export function isBlockedWorkerBuiltin(specifier) {
  if (typeof specifier !== "string" || !specifier) return false;
  const clean = specifier.trim().replace(/[?#].*$/, "");
  const bare = clean.startsWith("node:") ? clean.slice(5) : clean;
  return bare === "inspector" || bare.startsWith("inspector/") || bare === "internal" || bare.startsWith("internal/");
}

function sealMethod(target, key, fn) {
  if (!target || (typeof target !== "object" && typeof target !== "function")) return;
  const desc = Object.getOwnPropertyDescriptor(target, key);
  if (desc && desc.configurable === false) return;
  try {
    Object.defineProperty(target, key, {
      value: fn,
      writable: false,
      configurable: false,
      enumerable: desc?.enumerable ?? false,
    });
  } catch {}
}

function neutralizeInspectorObjects(getBuiltin, getBinding) {
  const thrower = function () {
    throw forbiddenInspector("node:inspector");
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
  if (typeof getBinding === "function") {
    let binding = null;
    try {
      binding = getBinding.call(process, "inspector");
    } catch {}
    if (binding) {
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
  }
}

export function lockdownWorkerChild() {
  if (lockedDown) return cachedBoot;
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

  sealMethod(wt, "parentPort", null);
  sealMethod(wt, "workerData", null);

  neutralizeInspectorObjects(origGetBuiltin, origBinding);

  sealMethod(process, "binding", function (name) {
    throw forbiddenBinding(name);
  });
  sealMethod(process, "_linkedBinding", function (name) {
    throw forbiddenBinding(name);
  });
  sealMethod(process, "getBuiltinModule", function (id) {
    if (isBlockedWorkerBuiltin(String(id ?? ""))) throw forbiddenInspector(id);
    return origGetBuiltin.call(process, id);
  });

  if (typeof module._load === "function") {
    const origLoad = module._load;
    sealMethod(module, "_load", function (request, parent, isMain) {
      if (isBlockedWorkerBuiltin(String(request ?? ""))) throw forbiddenInspector(request);
      return origLoad.call(this, request, parent, isMain);
    });
  }

  module.registerHooks({
    resolve(specifier, context, next) {
      if (isBlockedWorkerBuiltin(specifier)) throw forbiddenInspector(specifier);
      const result = next(specifier, context);
      if (isBlockedWorkerBuiltin(String(result?.url ?? ""))) throw forbiddenInspector(specifier);
      return result;
    },
  });

  try {
    module.syncBuiltinESMExports();
  } catch {}

  cachedBoot = Object.freeze({ port, bootData: Object.freeze(rawData), sharedSlot });
  return cachedBoot;
}
