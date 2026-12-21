import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { isHostCodeFile, isHostInternalCaller } from "./import-guard.mjs";
import { serviceError } from "./service-interest.mjs";

export function sealMethod(target, key, value) {
  if (!target || (typeof target !== "object" && typeof target !== "function")) return;
  const desc = Object.getOwnPropertyDescriptor(target, key);
  if (desc && desc.configurable === false) return;
  try {
    Object.defineProperty(target, key, {
      value,
      writable: false,
      configurable: false,
      enumerable: desc?.enumerable ?? false,
    });
  } catch {}
}

export function forbiddenLoader(what, data = {}) {
  return serviceError("forbidden", `plugin code cannot ${what} in the plugin worker host`, data);
}

function guardCompile(file) {
  if (isHostCodeFile(typeof file === "string" ? file : "")) {
    throw forbiddenLoader("compile code under a host file name", { file: String(file) });
  }
}

function sameAsFile(content, file) {
  try {
    const path = /^file:/i.test(file) ? fileURLToPath(file) : file;
    return typeof content === "string" && content === readFileSync(path, "utf8");
  } catch {
    return false;
  }
}

function guardModuleCompile(content, file) {
  if (!isHostCodeFile(typeof file === "string" ? file : "")) return;
  if (!isHostInternalCaller(file) && sameAsFile(content, file)) return;
  guardCompile(file);
}

function guardLoad(file) {
  if (isHostInternalCaller(typeof file === "string" ? file : "")) {
    throw forbiddenLoader("load a host file through Module", { file: String(file) });
  }
}

function sealVm(vm) {
  const defaultLoader = vm.constants?.USE_MAIN_CONTEXT_DEFAULT_LOADER;
  const safe = (options) => {
    const copy = options !== null && typeof options === "object" ? { ...options } : options;
    if (defaultLoader !== undefined && copy?.importModuleDynamically === defaultLoader) {
      throw forbiddenLoader("compile code with the main-context module loader");
    }
    guardCompile(typeof copy === "string" ? copy : copy?.filename);
    return copy;
  };
  const OrigScript = vm.Script;
  if (typeof OrigScript === "function") {
    const Script = function Script(code, options) {
      if (!new.target) throw new TypeError("Class constructor Script cannot be invoked without 'new'");
      return new OrigScript(code, safe(options));
    };
    Script.prototype = OrigScript.prototype;
    sealMethod(OrigScript.prototype, "constructor", Script);
    const base = Object.getPrototypeOf(OrigScript.prototype);
    if (base && base !== Object.prototype) {
      sealMethod(base, "constructor", function () {
        throw forbiddenLoader("construct a raw script");
      });
    }
    sealMethod(vm, "Script", Script);
  }
  for (const [name, at] of [["runInThisContext", 1], ["runInContext", 2], ["runInNewContext", 2], ["compileFunction", 2], ["createContext", 1]]) {
    const orig = vm[name];
    if (typeof orig !== "function") continue;
    sealMethod(vm, name, function (...args) {
      if (args.length > at) args[at] = safe(args[at]);
      return orig.apply(this, args);
    });
  }
}

function sealModule(Module) {
  const proto = Module?.prototype;
  if (!proto) return;
  const compile = proto._compile;
  if (typeof compile === "function") {
    sealMethod(proto, "_compile", function (content, filename, ...rest) {
      guardModuleCompile(content, filename);
      return compile.call(this, content, filename, ...rest);
    });
  }
  const load = proto.load;
  if (typeof load === "function") {
    sealMethod(proto, "load", function (filename, ...rest) {
      guardLoad(filename);
      return load.call(this, filename, ...rest);
    });
  }
  const extensions = Module._extensions;
  for (const key of Object.keys(extensions ?? {})) {
    const orig = extensions[key];
    if (typeof orig !== "function") continue;
    sealMethod(extensions, key, function (mod, filename, ...rest) {
      guardLoad(filename);
      return orig.call(this, mod, filename, ...rest);
    });
  }
}

export function sealCodeLoaders(getBuiltin) {
  sealVm(getBuiltin.call(process, "node:vm"));
  sealModule(getBuiltin.call(process, "node:module"));
}
