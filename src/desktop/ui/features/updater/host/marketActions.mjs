import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { MAX_ACTION_BYTES, actionRevocationOf, compareVersions, canonicalActionText, checkActionText, selectActionVersions } from "../../../../../../packages/plugin-market/src/index.mjs";
import { blockedView, isObject, marketError } from "./marketStore.mjs";

export const ACTION_CACHE_DIR = "actions";
export const ACTION_TIMEOUT_MS = 15 * 1000;

const sha256Of = (text) => createHash("sha256").update(text, "utf8").digest("hex");
const isLocal = (id) => id.startsWith("local/");

function idParam(params, method) {
  if (!isObject(params) || typeof params.id !== "string" || !params.id) throw marketError("bad-params", `market/v1.${method} expects { id }`);
  return params.id;
}

function revocationView(revocations, id, version) {
  const found = version ? actionRevocationOf(revocations, id, version) : null;
  return found ? { level: found.level, reasons: found.entries.map((entry) => entry.reason) } : null;
}

export function marketVersionOf(listed, entry) {
  if (!listed || !entry) return null;
  const sha = sha256Of(canonicalActionText(entry.doc));
  return listed.versions.find((version) => version.sha256 === sha)?.version ?? null;
}

function candidateOf(selected, installedVersion) {
  if (installedVersion) return selected.manual ? { entry: selected.manual.entry, fresh: !selected.manual.cooled, warned: selected.manual.warned } : null;
  if (selected.install) return { entry: selected.install.entry, fresh: selected.install.fresh, warned: false };
  return selected.manual ? { entry: selected.manual.entry, fresh: !selected.manual.cooled, warned: selected.manual.warned } : null;
}

export function createMarketActions({ dataDir, downloader, appVersion, platform, actions, context = () => ({ doc: null, now: Date.now(), revocations: null }), notify = () => undefined }) {
  const cacheDir = join(dataDir, ACTION_CACHE_DIR);
  let fromMarket = 0;

  const client = () => {
    const found = typeof actions === "function" ? actions() : actions;
    if (!found) throw marketError("actions-off", "The actions plugin is not running");
    return found;
  };

  const installedList = async () => {
    try {
      const list = (await client().list())?.actions ?? [];
      fromMarket = list.filter((entry) => !isLocal(entry.id)).length;
      return { on: true, byId: new Map(list.map((entry) => [entry.id, entry])) };
    } catch {
      return { on: false, byId: new Map() };
    }
  };

  const readCached = (sha256) => {
    const file = join(cacheDir, `${sha256}.json`);
    if (!existsSync(file)) return null;
    const text = readFileSync(file, "utf8");
    return sha256Of(text) === sha256 ? text : null;
  };

  const download = async (entry) => {
    const cached = readCached(entry.sha256);
    if (cached !== null) return cached;
    const text = await downloader.run(entry.url, async (source) => {
      const got = await source.get(entry.url, { timeoutMs: ACTION_TIMEOUT_MS, as: "bytes", maxBytes: MAX_ACTION_BYTES });
      if (got.missing) throw marketError("not-found", `${entry.url} is missing`);
      const body = got.bytes.toString("utf8");
      if (sha256Of(body) !== entry.sha256) throw marketError("bad-hash", "the action file does not match its SHA-256 in the index");
      return body;
    }, "the action file");
    mkdirSync(cacheDir, { recursive: true });
    writeFileSync(join(cacheDir, `${entry.sha256}.json`), text, "utf8");
    return text;
  };

  const opened = async (listed, entry) => {
    const text = await download(entry);
    const check = checkActionText(text, { kind: "market" });
    if (!check.ok) throw marketError("invalid", `${listed.id} ${entry.version} is not a valid action`, { errors: check.errors });
    const doc = JSON.parse(text);
    if (doc.id !== listed.id || doc.version !== entry.version) throw marketError("invalid", `the file is ${doc.id} ${doc.version}, not ${listed.id} ${entry.version}`);
    if (check.summary.risk !== entry.risk) throw marketError("invalid", `the file's risk is ${check.summary.risk}, but the index says ${entry.risk}`);
    return { doc, summary: check.summary, warnings: check.warnings };
  };

  const listedOf = (doc, id) => {
    const listed = (doc?.actions ?? []).find((item) => item.id === id);
    if (!listed) throw marketError("not-found", `Action ${id} is not in the market index`);
    return listed;
  };

  const selection = (listed, installedVersion, { now, revocations }) =>
    selectActionVersions(listed, { fuyuVersion: appVersion, platform, now, installed: installedVersion, revocations });

  const view = (listed, entry, { now, revocations }) => {
    const installedVersion = marketVersionOf(listed, entry);
    const selected = selection(listed, installedVersion, { now, revocations });
    const candidate = candidateOf(selected, installedVersion);
    const latest = [...listed.versions].sort((a, b) => compareVersions(b.version, a.version))[0];
    const shown = candidate?.entry ?? listed.versions.find((item) => item.version === installedVersion) ?? latest;
    const docVersion = typeof entry?.doc?.version === "string" ? entry.doc.version : null;
    return {
      id: listed.id,
      official: listed.publisher?.official === true,
      publisher: { github: listed.publisher?.github ?? "", official: listed.publisher?.official === true },
      title: shown.title,
      description: shown.description,
      icon: shown.icon ?? null,
      keywords: shown.keywords ?? [],
      platforms: shown.platforms ?? null,
      risk: shown.risk,
      firstPublishedAt: listed.firstPublishedAt ?? null,
      latestVersion: latest.version,
      installed: entry ? (installedVersion ? "market" : "other") : null,
      installedVersion: entry ? (installedVersion ?? docVersion) : null,
      enabled: entry ? entry.enabled === true : false,
      candidate: candidate
        ? {
            version: candidate.entry.version,
            risk: candidate.entry.risk,
            publishedAt: candidate.entry.publishedAt,
            fresh: candidate.fresh === true,
            warned: candidate.warned === true,
            urgent: Boolean(candidate.entry.urgent),
          }
        : null,
      blocked: blockedView(listed, selected, Boolean(installedVersion)),
      revoked: revocationView(revocations, listed.id, entry ? (installedVersion ?? docVersion) : null),
    };
  };

  const catalog = async (doc, { now, revocations }) => {
    const { on, byId } = await installedList();
    return { actions: (doc?.actions ?? []).map((listed) => view(listed, byId.get(listed.id) ?? null, { now, revocations })), actionsAvailable: on };
  };

  const details = async (doc, params, { now, revocations }) => {
    const id = idParam(params, "actionDetails");
    const listed = listedOf(doc, id);
    const { byId } = await installedList();
    const summary = view(listed, byId.get(id) ?? null, { now, revocations });
    const wanted = typeof params.version === "string" ? params.version : (summary.candidate?.version ?? (summary.installed === "market" ? summary.installedVersion : null) ?? summary.latestVersion);
    const versionEntry = listed.versions.find((item) => item.version === wanted) ?? listed.versions[0];
    const file = await opened(listed, versionEntry);
    return {
      ...summary,
      version: versionEntry.version,
      doc: file.doc,
      summary: file.summary,
      warnings: file.warnings,
      versions: listed.versions.map((item) => ({ version: item.version, publishedAt: item.publishedAt, risk: item.risk, urgent: Boolean(item.urgent) })),
    };
  };

  const save = async (listed, entry) => {
    const file = await opened(listed, entry);
    await client().save({ doc: file.doc, from: "market" });
    return file;
  };

  const install = async (doc, params, { now, revocations }) => {
    const id = idParam(params, "installAction");
    const listed = listedOf(doc, id);
    let entry = null;
    if (typeof params.version === "string" && params.version) {
      entry = listed.versions.find((item) => item.version === params.version) ?? null;
      if (entry && actionRevocationOf(revocations, id, entry.version)?.level === "disable") throw marketError("revoked", `${id} ${entry.version} has been revoked`);
    } else {
      const { byId } = await installedList();
      const selected = selection(listed, marketVersionOf(listed, byId.get(id) ?? null), { now, revocations });
      entry = selected.install?.entry ?? selected.manual?.entry ?? null;
    }
    if (!entry) throw marketError("not-found", `No version of ${id} can be installed here`);
    const file = await save(listed, entry);
    return { id, version: entry.version, summary: file.summary };
  };

  const uninstall = async (params) => {
    const id = idParam(params, "uninstallAction");
    const result = await client().remove({ id });
    return { id, removed: result?.removed === true };
  };

  const autoUpdate = async (doc, byId, { now, revocations }) => {
    const upgraded = [];
    for (const listed of doc.actions ?? []) {
      const entry = byId.get(listed.id);
      const installedVersion = marketVersionOf(listed, entry);
      const next = installedVersion ? selection(listed, installedVersion, { now, revocations }).autoUpdate : null;
      if (!next) continue;
      try {
        await save(listed, next.entry);
        upgraded.push({ name: listed.id, displayName: next.entry.title, from: installedVersion, to: next.entry.version });
        byId.set(listed.id, { ...entry, doc: { ...entry.doc, version: next.entry.version }, revoked: entry.revoked ?? null });
      } catch {
        continue;
      }
    }
    return upgraded;
  };

  const applyRevocations = async (byId, revocations) => {
    for (const entry of byId.values()) {
      if (isLocal(entry.id)) continue;
      const version = typeof entry.doc.version === "string" ? entry.doc.version : null;
      const found = version ? actionRevocationOf(revocations, entry.id, version) : null;
      const want = found?.level === "disable" ? { version, reason: found.entries[0].reason } : null;
      if (JSON.stringify(want) === JSON.stringify(entry.revoked ?? null)) continue;
      await client().setRevoked({ id: entry.id, revoked: want }).catch(() => undefined);
    }
  };

  const sync = async (doc, { now, revocations, update }) => {
    const { on, byId } = await installedList();
    if (!on) return [];
    const upgraded = doc && update ? await autoUpdate(doc, byId, { now, revocations }) : [];
    await applyRevocations(byId, revocations);
    return upgraded;
  };

  const withIndex = (run) => async (params) => {
    const { doc, ...rest } = context();
    if (!doc) throw marketError("no-index", "Market index is not available; refresh first");
    return run(doc, params, rest);
  };
  const announced = (run) => async (...args) => {
    const result = await run(...args);
    notify();
    return result;
  };

  return {
    catalog,
    sync,
    withCatalog: async (base) => {
      const { doc, ...rest } = context();
      return { ...base, ...(await catalog(doc, rest)) };
    },
    methods: {
      actionDetails: withIndex(details),
      installAction: announced(withIndex(install)),
      uninstallAction: announced(uninstall),
      hasActions: () => fromMarket > 0,
      checkActions: installedList,
    },
  };
}
