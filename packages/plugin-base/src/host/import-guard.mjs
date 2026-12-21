import module from "node:module";
import { serviceError } from "./service-interest.mjs";
import { sharedModules } from "./share.mjs";
import { insidePluginRoot } from "./versioned.mjs";

const HOST_DIR = new URL("./", import.meta.url).href;
const SDK_DIR = new URL("../", import.meta.url).href;
const NOT_LOCAL = /^(?:data|blob|https?):/i;
const caseless = process.platform === "win32";
let installed = false;
let hostLocked = false;

const plain = (url) => {
  const bare = String(url).replace(/[?#].*$/, "");
  return caseless ? bare.toLowerCase() : bare;
};

function isPublicSdkEntry(file) {
  return Object.values(sharedModules()).some((shared) => plain(shared) === file);
}

function isHostInternalCaller(parentURL) {
  if (!parentURL) return false;
  const p = plain(parentURL);
  if (!p.startsWith(plain(HOST_DIR)) && !p.startsWith(plain(SDK_DIR))) return false;
  return !isPublicSdkEntry(p);
}

function pluginCode(parentURL) {
  return insidePluginRoot(parentURL) && !plain(parentURL).startsWith(plain(SDK_DIR));
}

function hostInternal(url) {
  const file = plain(url);
  if (!file.startsWith(plain(HOST_DIR))) return false;
  return !isPublicSdkEntry(file);
}

export function guardedImport(parentURL, url) {
  if (hostLocked) {
    if (NOT_LOCAL.test(url)) return !isHostInternalCaller(parentURL);
    if (hostInternal(url)) return !isHostInternalCaller(parentURL);
  }
  if (!pluginCode(parentURL)) return false;
  return NOT_LOCAL.test(url) || hostInternal(url);
}

export function lockHostInternals() {
  hostLocked = true;
}

export function installImportGuard() {
  if (installed) return;
  installed = true;
  module.registerHooks({
    resolve(specifier, context, next) {
      const result = next(specifier, context);
      if (guardedImport(context.parentURL, String(result?.url ?? ""))) {
        throw serviceError("forbidden", `plugin code cannot import ${specifier}: a plugin loads its own files, Node built-ins and the public SDK entries`, { specifier });
      }
      return result;
    },
  });
}
