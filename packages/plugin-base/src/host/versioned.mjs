import { createHash } from "node:crypto";
import { readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { registerHostHooks } from "./module-hooks.mjs";
import { isAbsolute, join, relative } from "node:path";
import { pathToFileURL } from "node:url";

export const VERSION_PARAM = "fuyu-v";
const MAX_CONTENT_HASH_BYTES = 2 * 1024 * 1024;
const SKIPPED = (name) => name === "node_modules" || name.startsWith(".");

const roots = new Map();
const pluginRoots = new Set();
const nonces = new Map();
const caseless = process.platform === "win32";
const rootKey = (href) => (caseless ? href.toLowerCase() : href);
let installed = false;

function realRoot(root) {
  try {
    return realpathSync(root);
  } catch {
    return root;
  }
}

function normalizeExcluded(root, exclude) {
  const set = new Set();
  for (const item of exclude ?? []) {
    if (typeof item !== "string" || !item) continue;
    const rel = isAbsolute(item) ? relative(root, item) : item;
    const clean = rel.replace(/\\/g, "/").replace(/^\.\//, "");
    if (!clean || clean.startsWith("..")) continue;
    set.add(clean);
    if (/\.m?js$/i.test(clean)) set.add(clean.replace(/\.m?js$/i, ".css"));
  }
  return set;
}

function filesOf(root, excluded, dir = root, out = []) {
  for (const item of readdirSync(dir, { withFileTypes: true })) {
    if (SKIPPED(item.name)) continue;
    const path = join(dir, item.name);
    if (item.isDirectory()) filesOf(root, excluded, path, out);
    else if (item.isFile()) {
      const rel = relative(root, path).replace(/\\/g, "/");
      if (excluded.has(rel)) continue;
      out.push({ rel, path });
    }
  }
  return out;
}

export function bumpHostNonce(root) {
  const key = realRoot(root);
  const next = (nonces.get(key) ?? 0) + 1;
  nonces.set(key, next);
  return next;
}

export function hostToken(root, version, { exclude = [] } = {}) {
  const resolved = realRoot(root);
  const excluded = normalizeExcluded(resolved, exclude);
  const hash = createHash("sha256").update(resolved).update("\n");
  const nonce = nonces.get(resolved) ?? 0;
  if (nonce > 0) hash.update(`nonce:${nonce}\n`);
  for (const { rel, path } of filesOf(resolved, excluded).sort((a, b) => a.rel.localeCompare(b.rel))) {
    const { size, mtimeMs } = statSync(path);
    hash.update(`${rel}\0${size}\0`);
    if (size <= MAX_CONTENT_HASH_BYTES) hash.update(readFileSync(path));
    else hash.update(String(mtimeMs));
    hash.update("\n");
  }
  return `${version}-${hash.digest("hex").slice(0, 16)}`;
}

export function packageToken(root, version, options) {
  return hostToken(root, version, options);
}

function tokenOf(url) {
  if (typeof url !== "string" || !url.startsWith("file:")) return null;
  try {
    return new URL(url).searchParams.get(VERSION_PARAM);
  } catch {
    return null;
  }
}

function withToken(url, token) {
  const next = new URL(url);
  next.searchParams.set(VERSION_PARAM, token);
  return next.href;
}

function install() {
  if (installed) return;
  installed = true;
  registerHostHooks({
    resolve(specifier, context, next) {
      const result = next(specifier, context);
      const token = tokenOf(context.parentURL);
      const root = token === null ? undefined : roots.get(token);
      if (!root || !result?.url?.startsWith(root) || result.url.includes("?")) return result;
      return { ...result, url: withToken(result.url, token) };
    },
  });
}

export function versionedUrl(root, file, version, options) {
  install();
  const token = hostToken(root, version, options);
  const base = pathToFileURL(root).href;
  roots.set(token, base.endsWith("/") ? base : `${base}/`);
  for (const href of [base, pathToFileURL(realRoot(root)).href]) pluginRoots.add(rootKey(href.endsWith("/") ? href : `${href}/`));
  return withToken(pathToFileURL(file).href, token);
}

export function insidePluginRoot(url) {
  if (typeof url !== "string" || !url.startsWith("file:")) return false;
  const file = rootKey(url.replace(/[?#].*$/, ""));
  for (const root of pluginRoots) if (file.startsWith(root)) return true;
  return false;
}
