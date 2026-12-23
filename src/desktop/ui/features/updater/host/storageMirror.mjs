import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

export const STORAGE_MIRROR_KEY = "fuyu-plugin-storage";
const STORAGE_LOCAL_FILE = "storage-local.json";
const MAX_PLUGIN_STORAGE_BYTES = 32 * 1024;
const SEGMENT = /^[A-Za-z0-9@_][A-Za-z0-9@._-]{0,127}$/;

function isObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isStorageId(id) {
  if (typeof id !== "string") return false;
  const parts = id.split("/");
  const scoped = parts.length === 2 && parts[0].startsWith("@");
  return (parts.length === 1 || scoped) && parts.every((part) => SEGMENT.test(part) && !part.endsWith("."));
}

function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isObject(value)) return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  return JSON.stringify(value) ?? "null";
}

export function storagePrint(values) {
  const text = canonical(values);
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return `${text.length.toString(36)}-${hash.toString(36)}`;
}

function fits(values) {
  return Buffer.byteLength(JSON.stringify(values), "utf8") <= MAX_PLUGIN_STORAGE_BYTES;
}

export function parseStorageMirror(text) {
  if (typeof text !== "string") return [];
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    return [];
  }
  if (!Array.isArray(value)) return [];
  const taken = new Set();
  const items = [];
  for (const raw of value) {
    if (!isObject(raw) || !isStorageId(raw.id) || taken.has(raw.id) || !isObject(raw.values) || Object.keys(raw.values).length === 0 || !fits(raw.values)) continue;
    taken.add(raw.id);
    items.push({ id: raw.id, values: raw.values });
  }
  return items;
}

export function normalizeStorageLocal(value) {
  const seen = {};
  if (isObject(value) && isObject(value.seen)) {
    for (const [id, print] of Object.entries(value.seen)) {
      if (isStorageId(id) && typeof print === "string") seen[id] = print;
    }
  }
  return { seen };
}

export function reconcileStorage(host, mirror, local, unreadable = []) {
  const unknown = new Set(unreadable);
  const hostById = new Map(host.filter((item) => Object.keys(item.values).length > 0).map((item) => [item.id, item.values]));
  const mirrorById = new Map(mirror.map((item) => [item.id, item.values]));
  const ids = [...new Set([...hostById.keys(), ...mirrorById.keys(), ...Object.keys(local.seen)])];
  const replace = [];
  const kept = new Map();
  const seen = {};
  for (const id of ids) {
    const fromHost = hostById.get(id);
    const fromMirror = mirrorById.get(id);
    const h = fromHost ? storagePrint(fromHost) : null;
    const m = fromMirror ? storagePrint(fromMirror) : null;
    const s = local.seen[id] ?? null;
    if (unknown.has(id)) {
      if (fromMirror) kept.set(id, fromMirror);
      if (s !== null) seen[id] = s;
      continue;
    }
    if (fromMirror && m !== h && m !== s && (h === null || h === s)) {
      replace.push({ id, values: fromMirror });
      kept.set(id, fromMirror);
      seen[id] = m;
      continue;
    }
    if (!fromHost) continue;
    seen[id] = h;
    if (fromMirror || h !== s) kept.set(id, fromHost);
  }
  const order = [...mirror.map((item) => item.id), ...host.map((item) => item.id)].filter((id, index, all) => kept.has(id) && all.indexOf(id) === index);
  const next = order.map((id) => ({ id, values: kept.get(id) }));
  return {
    replace,
    mirror: next,
    seen,
    mirrorChanged: canonical(next) !== canonical(mirror),
    seenChanged: canonical(seen) !== canonical(local.seen),
  };
}

function readLocalFile(file) {
  try {
    return normalizeStorageLocal(JSON.parse(readFileSync(file, "utf8")));
  } catch {
    return { seen: {} };
  }
}

function writeLocalFile(file, local) {
  try {
    mkdirSync(dirname(file), { recursive: true });
    const tmp = `${file}.tmp`;
    writeFileSync(tmp, `${JSON.stringify(local)}\n`, "utf8");
    renameSync(tmp, file);
  } catch {
    return;
  }
}

export function createHostStorageMirror({ readKey, writeKey, list, replace, loadLocal, saveLocal }) {
  let running = null;
  let again = false;

  const once = async () => {
    let host;
    try {
      host = await list();
    } catch {
      return;
    }
    let before = null;
    try {
      before = await readKey();
    } catch {
      return;
    }
    const local = loadLocal();
    const plan = reconcileStorage(host.items, parseStorageMirror(before), local, host.unreadable);
    const seen = { ...plan.seen };
    for (const item of plan.replace) {
      await replace(item).catch(() => {
        if (Object.prototype.hasOwnProperty.call(local.seen, item.id)) seen[item.id] = local.seen[item.id];
        else delete seen[item.id];
      });
    }
    if (plan.mirrorChanged) {
      try {
        await writeKey(before, JSON.stringify(plan.mirror));
      } catch {
        return;
      }
    }
    if (plan.seenChanged || plan.replace.length > 0) saveLocal({ seen });
  };

  const run = () => {
    if (running) {
      again = true;
      return running;
    }
    running = once().finally(() => {
      running = null;
      if (again) {
        again = false;
        void run();
      }
    });
    return running;
  };

  return { run };
}

export function startStorageMirror(ctx, pluginStorage) {
  if (typeof ctx?.rust?.call !== "function" || !pluginStorage) return () => undefined;
  const localFile = join(ctx.dataDir, STORAGE_LOCAL_FILE);
  const sync = createHostStorageMirror({
    readKey: async () => {
      const response = await ctx.rust.call("settings.readKey", { key: STORAGE_MIRROR_KEY });
      if (!isObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.readKey unavailable");
      }
      return response.value ?? null;
    },
    writeKey: async (before, after) => {
      const response = await ctx.rust.call("settings.writeKey", { key: STORAGE_MIRROR_KEY, before, after });
      if (!isObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.writeKey unavailable");
      }
      if (after !== null && typeof response.value !== "string") {
        throw new Error("settings.writeKey did not save");
      }
      return response.value ?? null;
    },
    list: async () => {
      const { items = [], unreadable } = (await pluginStorage.list()) ?? {};
      return { items, unreadable };
    },
    replace: (item) => pluginStorage.replace(item),
    loadLocal: () => readLocalFile(localFile),
    saveLocal: (local) => writeLocalFile(localFile, local),
  });
  const trigger = () => void sync.run();
  trigger();
  const offChanged = typeof pluginStorage.on === "function" ? pluginStorage.on("changed", trigger) : () => undefined;
  const offSettings =
    typeof ctx.rust.on === "function"
      ? ctx.rust.on("settings.changed", (payload) => {
          if (Array.isArray(payload?.keys) && payload.keys.includes(STORAGE_MIRROR_KEY)) trigger();
        })
      : () => undefined;
  const stop = () => {
    void offChanged?.();
    offSettings?.();
  };
  if (typeof ctx.effect === "function") ctx.effect(() => stop, "updater.storage.mirror");
  return stop;
}
