import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

export const ACTIONS_KEY = "fuyu-actions";
const ACTIONS_LOCAL_FILE = "mirror-local.json";

function isObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (isObject(value)) return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  return JSON.stringify(value) ?? "null";
}

export function fingerprint(doc) {
  const text = canonical(doc);
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash ^= text.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return `${text.length.toString(36)}-${hash.toString(36)}`;
}

export function parseMirror(raw) {
  if (typeof raw !== "string") return [];
  let value;
  try {
    value = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(value)) return [];
  const seen = new Set();
  const items = [];
  for (const item of value) {
    if (!isObject(item) || typeof item.id !== "string" || !isObject(item.doc) || item.doc.id !== item.id || seen.has(item.id)) continue;
    seen.add(item.id);
    items.push({ id: item.id, doc: item.doc });
  }
  return items;
}

export function normalizeMirrorLocal(value) {
  const seen = {};
  if (isObject(value) && isObject(value.seen)) {
    for (const [id, print] of Object.entries(value.seen)) {
      if (typeof print === "string") seen[id] = print;
    }
  }
  return { seen };
}

export function reconcileMirror(host, mirror, local, unknown = new Set()) {
  const damaged = new Set([...unknown].map((id) => id.toLowerCase()));
  const hostById = new Map(host.map((doc) => [doc.id, doc]));
  const mirrorById = new Map(mirror.map((item) => [item.id, item.doc]));
  const ids = [...new Set([...hostById.keys(), ...mirrorById.keys(), ...Object.keys(local.seen)])];
  const save = [];
  const remove = [];
  const final = new Map();
  const seen = {};
  for (const id of ids) {
    const fromHost = hostById.get(id) ?? null;
    const fromMirror = mirrorById.get(id) ?? null;
    const h = fromHost ? fingerprint(fromHost) : null;
    const m = fromMirror ? fingerprint(fromMirror) : null;
    const s = local.seen[id] ?? null;
    if (damaged.has(id.toLowerCase()) && !fromHost) {
      if (fromMirror) final.set(id, fromMirror);
      if (s !== null) seen[id] = s;
      continue;
    }
    let kept = fromHost;
    if (h !== m && m !== s && h === s) {
      kept = fromMirror;
      if (fromMirror) save.push(fromMirror);
      else remove.push(id);
    }
    if (kept) {
      final.set(id, kept);
      seen[id] = fingerprint(kept);
    }
  }
  const order = [...host.map((doc) => doc.id), ...mirror.map((item) => item.id)].filter((id, index, all) => final.has(id) && all.indexOf(id) === index);
  const next = order.map((id) => ({ id, doc: final.get(id) }));
  return {
    save,
    remove,
    mirror: next,
    seen,
    mirrorChanged: canonical(next) !== canonical(mirror.map((item) => ({ id: item.id, doc: item.doc }))),
    seenChanged: canonical(seen) !== canonical(local.seen),
  };
}

function readLocalFile(file) {
  try {
    return normalizeMirrorLocal(JSON.parse(readFileSync(file, "utf8")));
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

export function createHostActionsMirror({ readKey, writeKey, list, save, remove, loadLocal, saveLocal }) {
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
    const plan = reconcileMirror(host.docs, parseMirror(before), local, host.unknown);
    const seen = { ...plan.seen };
    const keepOld = (id) => {
      if (Object.prototype.hasOwnProperty.call(local.seen, id)) seen[id] = local.seen[id];
      else delete seen[id];
    };
    for (const doc of plan.save) await save(doc).catch(() => keepOld(doc.id));
    for (const id of plan.remove) await remove(id).catch(() => keepOld(id));
    if (plan.mirrorChanged) {
      try {
        await writeKey(before, JSON.stringify(plan.mirror));
      } catch {
        return;
      }
    }
    if (plan.seenChanged || plan.save.length > 0 || plan.remove.length > 0) saveLocal({ seen });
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

export function startActionsMirror(ctx, { list, save, remove }) {
  if (typeof ctx?.rust?.call !== "function") return { trigger: () => undefined, stop: () => undefined };
  const localFile = join(ctx.dataDir, ACTIONS_LOCAL_FILE);
  const sync = createHostActionsMirror({
    readKey: async () => {
      const response = await ctx.rust.call("settings.readKey", { key: ACTIONS_KEY });
      if (!isObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.readKey unavailable");
      }
      return response.value ?? null;
    },
    writeKey: async (before, after) => {
      const response = await ctx.rust.call("settings.writeKey", { key: ACTIONS_KEY, before, after });
      if (!isObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.writeKey unavailable");
      }
      if (after !== null && typeof response.value !== "string") {
        throw new Error("settings.writeKey did not save");
      }
      return response.value ?? null;
    },
    list,
    save,
    remove,
    loadLocal: () => readLocalFile(localFile),
    saveLocal: (local) => writeLocalFile(localFile, local),
  });
  const trigger = () => void sync.run();
  const offSettings =
    typeof ctx.rust.on === "function"
      ? ctx.rust.on("settings.changed", (payload) => {
          if (Array.isArray(payload?.keys) && payload.keys.includes(ACTIONS_KEY)) trigger();
        })
      : () => undefined;
  const stop = () => {
    offSettings?.();
  };
  if (typeof ctx.effect === "function") ctx.effect(() => stop, "actions.mirror");
  return { trigger, stop };
}
