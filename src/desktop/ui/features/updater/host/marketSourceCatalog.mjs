import { DEFAULT_MARKET, parseName } from "../../../../../../packages/plugin-market/src/index.mjs";
import { OFFICIAL_SOURCE_ID, sourceIdOfPlugin } from "./marketSourcePins.mjs";
import { readSourceIndex, readSourceState } from "./marketSourceStore.mjs";
import { isObject, marketError } from "./marketStore.mjs";

export function loadPrivateSources({ dataDir, sources, now }) {
  return sources.map((source) => ({ source, ...readSourceIndex(dataDir, source, now), state: readSourceState(dataDir, source.id) }));
}

function collectUrls(value, out) {
  if (typeof value === "string") {
    if (value.startsWith("https://")) out.add(value);
  } else if (Array.isArray(value)) {
    for (const item of value) collectUrls(item, out);
  } else if (isObject(value)) {
    for (const item of Object.values(value)) collectUrls(item, out);
  }
}

export function tagged(plugin, source) {
  const { curation, stats, ...rest } = plugin;
  return { ...rest, privateSource: { id: source.id, name: source.name } };
}

function sourceView(entry, ignored, pluginCount) {
  const { source, doc, error, cached, state } = entry;
  return {
    id: source.id,
    name: source.name,
    official: false,
    indexUrl: source.indexUrl,
    revokedUrl: source.revokedUrl,
    keyId: source.trust.index[0].keyId,
    status: doc ? "ok" : cached || state.lastError ? "error" : "pending",
    error: error ?? state.lastError,
    serial: doc?.serial ?? null,
    updatedAt: state.updatedAt,
    pluginCount,
    ignored,
    revocationWarning: state.revocationWarning,
  };
}

export function composeCatalog({ officialDoc, officialError = null, officialUpdatedAt = null, officialRevocations, loaded, installedOfficial = [], pins = {} }) {
  const officialPlugins = officialDoc?.plugins ?? [];
  const protectedNames = new Set([...officialPlugins.map((plugin) => plugin.name), ...installedOfficial]);
  const isProtected = (name) => protectedNames.has(name) || parseName(name)?.scope === DEFAULT_MARKET.officialScope;
  const ignored = new Map(loaded.map((entry) => [entry.source.id, []]));
  const providers = new Map();
  for (const entry of loaded) {
    for (const plugin of entry.doc?.plugins ?? []) {
      if (isProtected(plugin.name)) {
        ignored.get(entry.source.id).push({ name: plugin.name, reason: "official-name" });
        continue;
      }
      providers.set(plugin.name, [...(providers.get(plugin.name) ?? []), entry.source]);
    }
  }
  const winner = new Map();
  for (const [name, sources] of providers) {
    if (sources.length === 1) {
      winner.set(name, sources[0].id);
      continue;
    }
    const pinned = sources.find((source) => source.id === pins[name]?.id);
    if (pinned) winner.set(name, pinned.id);
    for (const source of sources) {
      if (source !== pinned) ignored.get(source.id).push({ name, reason: "conflict", with: sources.filter((other) => other !== source).map((other) => other.name) });
    }
  }
  const privatePlugins = loaded.flatMap((entry) => (entry.doc?.plugins ?? []).filter((plugin) => winner.get(plugin.name) === entry.source.id).map((plugin) => tagged(plugin, entry.source)));
  const plugins = [...officialPlugins, ...privatePlugins];
  const bare = (list) => ({ format: 3, serial: 0, bundles: [], plugins: list });
  const compose = (list) => (officialDoc ? { ...officialDoc, plugins: list } : list.length > 0 ? bare(list) : null);
  const views = [
    { id: OFFICIAL_SOURCE_ID, name: OFFICIAL_SOURCE_ID, official: true, status: officialDoc ? "ok" : officialError ? "error" : "pending", error: officialError, serial: officialDoc?.serial ?? null, updatedAt: officialUpdatedAt, pluginCount: officialPlugins.length, ignored: [] },
    ...loaded.map((entry) => sourceView(entry, ignored.get(entry.source.id), privatePlugins.filter((plugin) => plugin.privateSource.id === entry.source.id).length)),
  ];
  const direct = new Set(loaded.flatMap((entry) => [entry.source.indexUrl, `${entry.source.indexUrl}.sig`, ...(entry.source.revokedUrl ? [entry.source.revokedUrl, `${entry.source.revokedUrl}.sig`] : [])]));
  for (const plugin of privatePlugins) collectUrls(plugin, direct);
  const catalog = {
    officialDoc,
    officialError,
    plugins,
    doc: compose(plugins),
    views,
    pins,
    direct,
    loaded,
    isProtected,
    viewFor: (id) => (id === OFFICIAL_SOURCE_ID ? officialDoc : compose([...officialPlugins, ...privatePlugins.filter((plugin) => plugin.privateSource.id === id)])),
  };
  catalog.revocations = effectiveRevocations(officialRevocations, catalog);
  catalog.revocationsPinned = effectiveRevocations(officialRevocations, catalog, true);
  return catalog;
}

export function effectiveRevocations(official, catalog, pinnedOnly = false) {
  const entries = [];
  const withdrawn = [];
  for (const entry of catalog.loaded) {
    const saved = entry.state.revocations;
    const provided = new Set((entry.doc?.plugins ?? []).map((plugin) => plugin.name));
    const kept = (saved.entries ?? []).filter((item) => !catalog.isProtected(item.name) && ((!pinnedOnly && provided.has(item.name)) || catalog.pins[item.name]?.id === entry.source.id));
    const prefix = (id) => `${entry.source.id}:${id}`;
    entries.push(...kept.map((item) => ({ ...item, id: prefix(item.id) })));
    const keptIds = new Set(kept.map((item) => item.id));
    withdrawn.push(...(saved.withdrawn ?? []).filter((item) => keptIds.has(item.id)).map((item) => ({ ...item, id: prefix(item.id) })));
  }
  if (entries.length === 0) return official;
  return { ...official, entries: [...(official.entries ?? []), ...entries], withdrawn: [...(official.withdrawn ?? []), ...withdrawn] };
}

export function pickPlugin(catalog, name, source = null) {
  if (source && source !== OFFICIAL_SOURCE_ID) {
    const entry = catalog.loaded.find((item) => item.source.id === source);
    if (!entry) throw marketError("not-found", `Source ${source} is not added`);
    if (!entry.doc) throw marketError("source-untrusted", `Source ${entry.source.name} is not loaded (${entry.error ?? "no index yet"})`);
    const plugin = entry.doc.plugins.find((item) => item.name === name);
    if (!plugin) throw marketError("not-found", `Plugin ${name} is not in source ${entry.source.name}`);
    if (catalog.isProtected(name)) throw marketError("source-official-name", `${name} belongs to the official market; a team source cannot provide it`);
    return tagged(plugin, entry.source);
  }
  const found = catalog.plugins.find((item) => item.name === name && (source !== OFFICIAL_SOURCE_ID || sourceIdOfPlugin(item) === OFFICIAL_SOURCE_ID));
  if (found) return found;
  const providers = catalog.loaded.filter((entry) => entry.doc?.plugins.some((item) => item.name === name));
  if (providers.length > 1) throw marketError("source-conflict", `${name} comes from several team sources; choose one`, { sources: providers.map((entry) => ({ id: entry.source.id, name: entry.source.name })) });
  return null;
}
