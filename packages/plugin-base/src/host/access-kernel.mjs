import { realpathSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { ACCESS_FILE, AccessRecord, inside, outsidePlugins } from "./access.mjs";
import { dataDirOf } from "./data.mjs";
import { declaresHost } from "./http.mjs";
import { SOURCE } from "./sources.mjs";
import { INTERNAL } from "./status.mjs";

function real(path) {
  if (!path) return null;
  return outsidePlugins(() => {
    try {
      return realpathSync(path);
    } catch {
      return null;
    }
  });
}

function variants(path) {
  const resolved = real(path);
  return resolved && resolved !== path ? [path, resolved] : path ? [path] : [];
}

export function commonRoot(a, b, home = homedir()) {
  let root = a;
  while (!inside(root, b)) {
    const parent = dirname(root);
    if (parent === root) return null;
    root = parent;
  }
  return dirname(root) === root || inside(root, home) ? null : root;
}

function moduleDir(ctx, name) {
  try {
    const url = new URL(name, ctx.baseUrl);
    return url.protocol === "file:" ? dirname(fileURLToPath(url)) : null;
  } catch {
    return null;
  }
}

function resolved(path) {
  const whole = real(path);
  if (whole) return whole;
  const parent = real(dirname(path));
  return parent ? join(parent, basename(path)) : null;
}

function linkToward(path, roots) {
  if (!roots.some((root) => inside(path, root))) return false;
  const target = real(path);
  return Boolean(target) && target !== path;
}

export function recordAccess(ctx, { dir, dataRoot, builtins, appVersion, saveAfterMs, fileName = ACCESS_FILE }) {
  const memo = new Map();
  const here = fileURLToPath(new URL("..", import.meta.url));
  const shared = [...variants(commonRoot(here, builtins ?? here)), ...variants(dataRoot)];
  const found = (id) => {
    const known = memo.get(id);
    if (known && known.entry.options === known.options) return known;
    const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options.id === id) : null;
    if (!entry || INTERNAL.has(entry.options.name)) return null;
    const meta = entry.options[SOURCE] ?? null;
    let data = null;
    try {
      data = dataDirOf(dataRoot, id);
    } catch {
      data = null;
    }
    const roots = [...variants(meta?.root ?? moduleDir(ctx, entry.options.name)), ...variants(data)];
    const next = { entry, options: entry.options, meta, roots, version: meta?.version ?? appVersion ?? "0.0.0" };
    memo.set(id, next);
    return next;
  };
  const ignorePath = (id, path) => {
    const roots = [...(found(id)?.roots ?? []), ...shared];
    if (roots.some((root) => inside(root, path))) return true;
    const actual = resolved(path);
    if (actual && actual !== path && roots.some((root) => inside(root, actual))) return true;
    return linkToward(path, roots);
  };
  const access = new AccessRecord({ file: fileName ? join(dir, fileName) : null, saveAfterMs, versionOf: (id) => found(id)?.version ?? null, ignorePath }).load();
  const summary = (id) => {
    const meta = found(id)?.meta;
    const network = meta?.source !== "builtin" && meta?.declared ? meta.declared.network.map((host) => host.toLowerCase()) : null;
    return access.summary(id, { declaredHost: network ? (host) => declaresHost(host, network) : null });
  };
  return { access, summary };
}
