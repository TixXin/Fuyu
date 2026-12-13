import { existsSync, unwatchFile, utimesSync, watchFile } from "node:fs";
import { join, resolve } from "node:path";
import { SOURCE } from "./sources.mjs";
import { bumpHostNonce } from "./versioned.mjs";

export const DEV_POLL_MS = 500;
export const DEV_SETTLE_MS = 400;

function companionCss(file) {
  return typeof file === "string" && /\.m?js$/i.test(file) ? file.replace(/\.m?js$/i, ".css") : null;
}

export function devFiles(ctx, dir) {
  const files = new Map();
  for (const entry of ctx.loader?.entries() ?? []) {
    const { source, path } = entry.options;
    if (source !== "dev" || typeof path !== "string" || !path) continue;
    const root = resolve(dir, path);
    const meta = entry.options[SOURCE];
    const clientFiles = (meta?.clients ?? []).flatMap((client) => {
      const css = companionCss(client.file);
      return css ? [client.file, css] : [client.file];
    });
    const entryFiles = [meta?.host, ...clientFiles].filter((file) => typeof file === "string");
    for (const file of [join(root, "package.json"), ...entryFiles]) files.set(file, root);
  }
  return files;
}

export function touchDevPlugin(ctx, dir, id) {
  const entry = [...(ctx.loader?.entries() ?? [])].find((item) => item.options.id === id && item.options.source === "dev");
  if (!entry || typeof entry.options.path !== "string") return 0;
  const root = resolve(dir, entry.options.path);
  bumpHostNonce(root);
  const now = new Date();
  let touched = 0;
  for (const [file, owner] of devFiles(ctx, dir)) {
    if (owner !== root || !existsSync(file)) continue;
    utimesSync(file, now, now);
    touched += 1;
  }
  return touched;
}

export function watchDevBuilds(ctx, { dir, include, pollMs = DEV_POLL_MS, settleMs = DEV_SETTLE_MS, onReload } = {}) {
  const watched = new Map();
  const changed = new Set();
  let settle = null;
  let running = Promise.resolve();
  let closed = false;

  const reload = () => {
    const roots = [...changed];
    changed.clear();
    running = running.then(async () => {
      if (closed) return;
      try {
        await include.reapply();
        ctx.clients?.recheck();
        onReload?.(roots);
      } catch (error) {
        ctx.logger("dev").warn(error);
      }
    });
  };

  const listenerFor = (root) => (current, previous) => {
    if (current.mtimeMs === previous.mtimeMs && current.size === previous.size) return;
    changed.add(root);
    clearTimeout(settle);
    settle = setTimeout(reload, settleMs);
  };

  const sync = () => {
    if (closed) return;
    const files = devFiles(ctx, dir);
    for (const [file, root] of files) {
      if (watched.has(file)) continue;
      const listener = listenerFor(root);
      watchFile(file, { interval: pollMs, persistent: false }, listener);
      watched.set(file, listener);
    }
    for (const [file, listener] of watched) {
      if (files.has(file)) continue;
      unwatchFile(file, listener);
      watched.delete(file);
    }
  };

  sync();
  const resync = setInterval(sync, pollMs * 4);
  resync.unref?.();
  const off = ctx.on("loader/entry-init", () => queueMicrotask(sync));
  ctx.effect(
    () => () => {
      closed = true;
      off();
      clearTimeout(settle);
      clearInterval(resync);
      for (const [file, listener] of watched) unwatchFile(file, listener);
      watched.clear();
    },
    "development plugin reloads",
  );
  return { files: () => [...watched.keys()], settled: () => running };
}
