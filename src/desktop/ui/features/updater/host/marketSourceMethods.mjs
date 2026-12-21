import { join } from "node:path";
import { SOURCES_FILE, buildSource, fingerprintOf, isSourceId, readSources, writeSources } from "./marketSourceConfig.mjs";
import { composeCatalog, loadPrivateSources } from "./marketSourceCatalog.mjs";
import { REJECTING_CODES, refreshPrivateSource } from "./marketSourceRefresh.mjs";
import { removeSourceFiles } from "./marketSourceStore.mjs";
import { marketError, readInstalledPackages, readState, readVerifiedCachedIndex, toTimestamp } from "./marketStore.mjs";

const keyView = (key) => ({ keyId: key.keyId, publicKey: key.publicKey, fingerprint: fingerprintOf(key.keyId) });

export function createPrivateSources({ dataDir, pluginsDir, sourcesFile = join(dataDir, SOURCES_FILE), trust, downloader, direct, nowFn }) {
  const list = () => readSources(sourcesFile);

  const compose = () => {
    const state = readState(dataDir);
    const now = nowFn();
    const official = readVerifiedCachedIndex(dataDir, trust, now, state.lastIndexSerial);
    const catalog = composeCatalog({
      officialDoc: official.doc,
      officialError: official.error,
      officialUpdatedAt: state.updatedAt,
      officialRevocations: state.revocations,
      loaded: loadPrivateSources({ dataDir, sources: list(), now }),
      installedOfficial: readInstalledPackages(pluginsDir).filter((item) => item.official).map((item) => item.id),
      pins: state.pluginSources,
    });
    direct.clear();
    for (const url of catalog.direct) direct.add(url);
    return catalog;
  };

  const find = (id) => {
    if (!isSourceId(id)) throw marketError("bad-params", "expects { id } of a team source");
    const source = list().find((item) => item.id === id);
    if (!source) throw marketError("not-found", `Source ${id} is not added`);
    return source;
  };

  const refreshAll = async (only = null) => {
    const now = nowFn();
    const results = [];
    for (const source of list().filter((item) => !only || item.id === only)) results.push(await refreshPrivateSource({ source, dataDir, downloader, now }));
    return results;
  };

  const inspectSource = (params) => {
    const source = buildSource(params, { officialTrust: trust, existing: list() });
    return {
      id: source.id,
      name: source.name,
      indexUrl: source.indexUrl,
      revokedUrl: source.revokedUrl,
      index: keyView(source.trust.index[0]),
      revocation: source.trust.revocation[0] ? keyView(source.trust.revocation[0]) : null,
    };
  };

  const addSource = async (params) => {
    const source = buildSource(params, { officialTrust: trust, existing: list() });
    if (params.confirmKeyId !== source.trust.index[0].keyId) throw marketError("source-unconfirmed", "Confirm the key fingerprint shown for this source before adding it");
    source.addedAt = toTimestamp(nowFn());
    const result = await refreshPrivateSource({ source, dataDir, downloader, now: nowFn() });
    if (!result.ok && REJECTING_CODES.includes(result.code)) {
      removeSourceFiles(dataDir, source.id);
      throw marketError(result.code, `The source was not added: its index did not pass verification (${result.code})`);
    }
    writeSources(sourcesFile, [...list(), source]);
    return { id: source.id, loaded: result.ok };
  };

  const removeSource = (params) => {
    const source = find(params?.id);
    writeSources(sourcesFile, list().filter((item) => item.id !== source.id));
    removeSourceFiles(dataDir, source.id);
    const pins = readState(dataDir).pluginSources;
    return { id: source.id, removed: true, installed: Object.keys(pins).filter((name) => pins[name].id === source.id) };
  };

  return { list, compose, refreshAll, find, methods: { inspectSource, addSource, removeSource } };
}
