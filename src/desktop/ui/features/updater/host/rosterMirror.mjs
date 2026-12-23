import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { LEGACY_SECRET_WORDS, declaredLocalKeys, listedKeys, looksSecret, takeLocal } from "../../../utils/pluginConfigKeys.mjs";

export const ROSTER_KEY = "fuyu-market-plugins";
const ROSTER_LOCAL_FILE = "roster-local.json";
const ROSTER_LOCAL_VERSION = 2;
const MAX_ROSTER_CONFIG_BYTES = 16 * 1024;
const CONFIG_UNREAD = new Set(["file-unreadable", "file-damaged"]);
const PLUGIN_ID = /^@[A-Za-z0-9][A-Za-z0-9._-]*\/[A-Za-z0-9][A-Za-z0-9._-]*$/;

function isPlainObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isRosterId(id) {
  return typeof id === "string" && PLUGIN_ID.test(id) && !id.split("/").some((part) => part.endsWith("."));
}

function tidy(value, words) {
  if (Array.isArray(value)) return value.map((item) => tidy(item, words));
  if (!isPlainObject(value)) return value;
  const next = {};
  for (const field of Object.keys(value).sort()) {
    if (!looksSecret(field, words) && value[field] !== undefined) next[field] = tidy(value[field], words);
  }
  return next;
}

function sized(item, config) {
  if (Object.keys(config).length === 0) return item;
  if (Buffer.byteLength(JSON.stringify(config), "utf8") > MAX_ROSTER_CONFIG_BYTES) return { ...item, configOmitted: "tooLarge" };
  return { ...item, config };
}

function withConfig(item, config, declared = [], stated = undefined, words = undefined) {
  if (item.source !== "market") return item;
  const { kept, local } = takeLocal(isPlainObject(config) ? tidy(config, words) : {}, declared);
  const names = listedKeys(stated, local);
  return { ...sized(item, kept), ...(names.length > 0 ? { configLocal: names } : {}) };
}

const bare = ({ id, source, enabled }) => ({ id, source, enabled });

export function rosterItemOf(plugin) {
  return withConfig(bare(plugin), plugin.config, plugin.localKeys);
}

function wasSeenBeforeUpgrade(known, plugin) {
  const base = bare(plugin);
  if (plugin.source !== "market" || !plugin.config) return known === rosterPrint(base);
  return (
    known === rosterPrint(sized(base, tidy(plugin.config))) ||
    known === rosterPrint(sized(base, tidy(plugin.config, LEGACY_SECRET_WORDS))) ||
    known === rosterPrint(withConfig(base, plugin.config, plugin.localKeys, undefined, LEGACY_SECRET_WORDS))
  );
}

function withoutDeclared(item, declared = []) {
  if (!item.config || !declared.some((key) => key in item.config)) return item;
  return withConfig(bare(item), item.config, declared, item.configLocal);
}

export function parseRoster(text) {
  if (typeof text !== "string") return [];
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    return [];
  }
  if (!Array.isArray(value)) return [];
  const items = [];
  const taken = new Set();
  for (const raw of value) {
    if (!isPlainObject(raw) || !isRosterId(raw.id) || taken.has(raw.id)) continue;
    taken.add(raw.id);
    const base = { id: raw.id, source: raw.source === "manual" ? "manual" : "market", enabled: raw.enabled !== false };
    const item = withConfig(base, raw.config, [], raw.configLocal);
    items.push(raw.configOmitted === "tooLarge" && item.source === "market" && !item.config ? { ...item, configOmitted: "tooLarge" } : item);
  }
  return items;
}

export function normalizeRosterLocal(value) {
  const raw = isPlainObject(value) ? value : {};
  const seen = {};
  if (isPlainObject(raw.seen)) {
    for (const [id, print] of Object.entries(raw.seen)) {
      if (isRosterId(id) && typeof print === "string") seen[id] = print;
    }
  }
  const dismissed = Array.isArray(raw.dismissed) ? [...new Set(raw.dismissed.filter(isRosterId))].sort() : [];
  return { seen, dismissed };
}

export function rosterPrint(item) {
  const text = JSON.stringify([item.id, item.source, item.enabled, item.config ?? null, item.configOmitted ?? null, ...(item.configLocal ? [item.configLocal] : [])]);
  let hash = 0x811c9dc5;
  for (let at = 0; at < text.length; at += 1) {
    hash ^= text.charCodeAt(at);
    hash = Math.imul(hash, 0x01000193);
  }
  return `${(hash >>> 0).toString(16)}:${text.length}`;
}

function localText(local) {
  return JSON.stringify([Object.keys(local.seen).sort().map((id) => [id, local.seen[id]]), [...local.dismissed].sort()]);
}

export function reconcileRoster(roster, local, installed, unread = new Set()) {
  const next = new Map(roster.map((item) => [item.id, item]));
  const seen = {};
  const dismissed = new Set(local.dismissed);
  for (const plugin of installed) {
    if (!isRosterId(plugin.id)) continue;
    const item = rosterItemOf(plugin);
    const print = rosterPrint(item);
    const known = local.seen[plugin.id];
    const listed = next.get(plugin.id);
    const changedHere = known !== undefined && known !== print && !wasSeenBeforeUpgrade(known, plugin);
    next.set(plugin.id, listed && !changedHere ? withoutDeclared(listed, plugin.localKeys) : item);
    seen[plugin.id] = print;
    dismissed.delete(plugin.id);
  }
  for (const id of Object.keys(local.seen)) {
    if (id in seen) continue;
    if (unread.has(id)) {
      seen[id] = local.seen[id];
      continue;
    }
    next.delete(id);
    dismissed.add(id);
  }
  const nextRoster = [...next.values()];
  const nextLocal = { seen, dismissed: [...dismissed].sort() };
  return {
    roster: nextRoster,
    local: nextLocal,
    rosterChanged: JSON.stringify(roster) !== JSON.stringify(nextRoster),
    localChanged: localText(local) !== localText(nextLocal),
  };
}

function readLocalFile(file) {
  if (!existsSync(file)) return { seen: {}, dismissed: [] };
  try {
    const raw = JSON.parse(readFileSync(file, "utf8"));
    const local = normalizeRosterLocal(raw);
    return raw?.version === ROSTER_LOCAL_VERSION ? local : { seen: {}, dismissed: local.dismissed, outdated: true };
  } catch {
    return { seen: {}, dismissed: [] };
  }
}

function writeLocalFile(file, local) {
  try {
    mkdirSync(dirname(file), { recursive: true });
    const tmp = `${file}.tmp`;
    writeFileSync(tmp, `${JSON.stringify({ version: ROSTER_LOCAL_VERSION, ...local })}\n`, "utf8");
    renameSync(tmp, file);
  } catch {
    return;
  }
}

export function createHostRosterMirror({ readKey, writeKey, installed, config, loadLocal, saveLocal, onError = () => undefined }) {
  let running = null;
  let again = false;

  const once = async () => {
    let plugins;
    const unread = new Set();
    try {
      const list = await installed();
      plugins = [];
      for (const { id, source, enabled } of list) {
        let entry = null;
        try {
          if (source === "market") entry = await config(id);
        } catch (error) {
          if (!CONFIG_UNREAD.has(error?.code)) throw error;
          unread.add(id);
          continue;
        }
        plugins.push({ id, source, enabled, config: entry?.values ?? null, localKeys: declaredLocalKeys(entry?.schema) });
      }
    } catch (error) {
      onError(error);
      return;
    }
    let before = null;
    try {
      before = await readKey();
    } catch {
      return;
    }
    const local = loadLocal();
    const next = reconcileRoster(parseRoster(before), local, plugins, unread);
    if (next.rosterChanged) {
      try {
        await writeKey(before, JSON.stringify(next.roster));
      } catch {
        return;
      }
    }
    if (next.localChanged || local.outdated) saveLocal(next.local);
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

export function startRosterMirror(ctx, market, pluginConfig, options = {}) {
  if (typeof ctx?.rust?.call !== "function") return () => undefined;
  const localFile = join(ctx.dataDir, ROSTER_LOCAL_FILE);
  const readInstalled =
    typeof options?.installed === "function"
      ? options.installed
      : async () => (await market.catalog()).installed ?? [];
  const sync = createHostRosterMirror({
    readKey: async () => {
      const response = await ctx.rust.call("settings.readKey", { key: ROSTER_KEY });
      if (!isPlainObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.readKey unavailable");
      }
      return response.value ?? null;
    },
    writeKey: async (before, after) => {
      const response = await ctx.rust.call("settings.writeKey", { key: ROSTER_KEY, before, after });
      if (!isPlainObject(response) || !Object.prototype.hasOwnProperty.call(response, "value")) {
        throw new Error("settings.writeKey unavailable");
      }
      if (after !== null && typeof response.value !== "string") {
        throw new Error("settings.writeKey did not save");
      }
      return response.value ?? null;
    },
    installed: readInstalled,
    config: async (id) => (await pluginConfig.get({ id })) ?? { values: {} },
    loadLocal: () => readLocalFile(localFile),
    saveLocal: (local) => writeLocalFile(localFile, local),
    onError: (error) => ctx.logger?.("updater").warn(error),
  });
  const trigger = () => void sync.run();
  const onLoaderEntry = (entry) => {
    if (isRosterId(entry?.options?.id)) trigger();
  };
  trigger();
  const offMarket = typeof market?.subscribe === "function" ? market.subscribe(trigger) : () => undefined;
  const offConfig = typeof pluginConfig?.on === "function" ? pluginConfig.on("changed", trigger) : () => undefined;
  const offSettings =
    typeof ctx.rust.on === "function"
      ? ctx.rust.on("settings.changed", (payload) => {
          if (Array.isArray(payload?.keys) && payload.keys.includes(ROSTER_KEY)) trigger();
        })
      : () => undefined;
  const offEntryInit = typeof ctx.on === "function" ? ctx.on("loader/entry-init", onLoaderEntry) : () => undefined;
  const offEntryDispose = typeof ctx.on === "function" ? ctx.on("loader/partial-dispose", onLoaderEntry) : () => undefined;
  const stop = () => {
    offMarket();
    void offConfig?.();
    offSettings?.();
    offEntryInit?.();
    offEntryDispose?.();
  };
  if (typeof ctx.effect === "function") ctx.effect(() => stop, "updater.roster.mirror");
  return stop;
}
