import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { MAX_TRY_BYTES, TRY_FILES, compareVersions, selectVersions } from "../../../../packages/plugin-market/src/index.mjs";
import { isObject, marketError } from "./marketStore.mjs";

export const TRY_DIR = "try";
export const TRY_KEEP = 8;
export const TRY_TIMEOUT_MS = 30 * 1000;
export const TRY_FILE_NAMES = Object.freeze({ page: "index.html", script: "try.js", style: "try.css" });

const SHA256 = /^[0-9a-f]{64}$/;

function httpsUrl(value) {
  try {
    return new URL(value).protocol === "https:";
  } catch {
    return false;
  }
}

export function tryEntryOf(versionEntry) {
  const value = versionEntry?.try;
  if (!isObject(value)) return null;
  const files = {};
  for (const key of TRY_FILES) {
    const asset = value[key];
    if (!isObject(asset) || typeof asset.url !== "string" || !httpsUrl(asset.url) || !SHA256.test(asset.sha256 ?? "")) return null;
    if (!Number.isSafeInteger(asset.size) || asset.size <= 0 || asset.size > MAX_TRY_BYTES) return null;
    files[key] = { url: asset.url, sha256: asset.sha256, size: asset.size };
  }
  return files;
}

export const tryPackageId = (files) => createHash("sha256").update(TRY_FILES.map((key) => files[key].sha256).join("\n")).digest("hex");

export function tryVersionOf(plugin, { version, appVersion, platform, now, revocations }) {
  if (plugin?.publisher?.official !== true || !Array.isArray(plugin.versions)) return null;
  if (typeof version === "string") return plugin.versions.find((entry) => entry?.version === version) ?? null;
  const selected = selectVersions(plugin, { fuyuVersion: appVersion, platform, now, installed: null, revocations });
  return selected?.manual?.entry ?? selected?.install?.entry ?? [...plugin.versions].sort((a, b) => compareVersions(b.version, a.version))[0] ?? null;
}

export function createMarketTry({ dataDir, downloader, context }) {
  const root = join(dataDir, TRY_DIR);
  const pending = new Map();

  const complete = (id) => Object.values(TRY_FILE_NAMES).every((name) => existsSync(join(root, id, name)));

  const fetchFile = (asset) => downloader.run(asset.url, async (source) => {
    const res = await source.get(asset.url, { timeoutMs: TRY_TIMEOUT_MS, as: "bytes", maxBytes: asset.size });
    if (res.missing) return null;
    if (res.bytes.length !== asset.size) throw marketError("invalid", "the try package file does not have the size in the index");
    if (createHash("sha256").update(res.bytes).digest("hex") !== asset.sha256) throw marketError("bad-sha256", "the try package file does not match the SHA-256 in the index");
    return res.bytes;
  }, "the try package");

  const prune = (keep) => {
    let names = [];
    try {
      names = readdirSync(root).filter((name) => name !== keep && !pending.has(name.split(".")[0]));
    } catch {
      return;
    }
    const aged = names.map((name) => {
      try {
        return { name, at: statSync(join(root, name)).mtimeMs };
      } catch {
        return { name, at: 0 };
      }
    }).sort((a, b) => b.at - a.at);
    for (const { name } of aged.filter((item, index) => !SHA256.test(item.name) || index >= TRY_KEEP - 1)) {
      try {
        rmSync(join(root, name), { recursive: true, force: true });
      } catch {
        continue;
      }
    }
  };

  const download = async (id, files) => {
    const temp = join(root, `${id}.${process.pid}.tmp`);
    try {
      const bodies = await Promise.all(TRY_FILES.map((key) => fetchFile(files[key])));
      if (bodies.some((body) => !body)) throw marketError("not-found", "the try package is not at the address in the index");
      rmSync(temp, { recursive: true, force: true });
      mkdirSync(temp, { recursive: true });
      TRY_FILES.forEach((key, index) => writeFileSync(join(temp, TRY_FILE_NAMES[key]), bodies[index]));
      rmSync(join(root, id), { recursive: true, force: true });
      renameSync(temp, join(root, id));
      prune(id);
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  };

  return {
    get: async (params) => {
      if (!isObject(params) || typeof params.name !== "string" || !params.name.trim()) throw marketError("bad-params", "tryPackage expects { name, version? }");
      if (params.version !== undefined && typeof params.version !== "string") throw marketError("bad-params", "tryPackage expects { name, version? }");
      const { doc, ...rest } = context();
      const plugin = Array.isArray(doc?.plugins) ? doc.plugins.find((item) => item?.name === params.name.trim()) : null;
      const entry = plugin ? tryVersionOf(plugin, { ...rest, version: params.version }) : null;
      const files = tryEntryOf(entry);
      if (!files) return null;
      const id = tryPackageId(files);
      if (!complete(id)) {
        let job = pending.get(id);
        if (!job) {
          job = download(id, files).finally(() => pending.delete(id));
          pending.set(id, job);
        }
        await job;
      }
      return { id, version: entry.version };
    },
  };
}
