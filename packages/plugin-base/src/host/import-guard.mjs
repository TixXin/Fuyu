import { registerHostHooks } from "./module-hooks.mjs";
import { serviceError } from "./service-interest.mjs";
import { sharedModules } from "./share.mjs";
import { insidePluginRoot } from "./versioned.mjs";
import { isAbsolute } from "node:path";
import { pathToFileURL } from "node:url";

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

function fileUrlOf(value) {
  if (typeof value !== "string" || !value) return null;
  try {
    if (/^file:/i.test(value)) return new URL(value).href;
    if (isAbsolute(value)) return pathToFileURL(value).href;
  } catch {}
  return null;
}

function sdkFileOf(value) {
  const url = fileUrlOf(value);
  if (!url) return null;
  const p = plain(url);
  return p.startsWith(plain(HOST_DIR)) || p.startsWith(plain(SDK_DIR)) ? p : null;
}

export function isHostCodeFile(value) {
  return sdkFileOf(value) !== null;
}

export function isHostInternalCaller(value) {
  const p = sdkFileOf(value);
  return p !== null && !isPublicSdkEntry(p);
}

function pluginCode(parentURL) {
  return insidePluginRoot(parentURL) && !plain(parentURL).startsWith(plain(SDK_DIR));
}

function hostInternal(url) {
  const file = plain(url);
  if (!file.startsWith(plain(HOST_DIR))) return false;
  return !isPublicSdkEntry(file);
}

const requireKind = (conditions) => Array.isArray(conditions) && conditions.includes("require");

export function guardedImport(parentURL, url, conditions = null) {
  if (hostLocked && (NOT_LOCAL.test(url) || hostInternal(url))) return requireKind(conditions) || !isHostCodeFile(parentURL);
  if (!pluginCode(parentURL)) return false;
  return NOT_LOCAL.test(url) || hostInternal(url);
}

export function lockHostInternals() {
  hostLocked = true;
}

export function installImportGuard() {
  if (installed) return;
  installed = true;
  registerHostHooks({
    resolve(specifier, context, next) {
      const result = next(specifier, context);
      if (guardedImport(context.parentURL, String(result?.url ?? ""), context.conditions)) {
        throw serviceError("forbidden", `plugin code cannot import ${specifier}: a plugin loads its own files, Node built-ins and the public SDK entries`, { specifier });
      }
      return result;
    },
  });
}
