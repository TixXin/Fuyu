import { readFileSync } from "node:fs";
import { resolve } from "node:path";

export const INDEX_URL = "https://raw.githubusercontent.com/TixXin/fuyu-plugins/main/index.v3.json";
export const RELEASES_URL = "https://api.github.com/repos/TixXin/fuyu-plugins/releases";
export const REPORTS_ENV = "FUYU_PLUGIN_REPORTS_URL";
export const SELF_DOWNLOADS = 3;
const PAGES = 5;
const REMOTE = /^https?:\/\//i;

async function fetchText(fetchImpl, url, init) {
  const response = await fetchImpl(url, { ...init, signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return response.text();
}

export async function readSource(source, { cwd, fetchImpl }) {
  if (REMOTE.test(source)) return fetchText(fetchImpl, source);
  return readFileSync(resolve(cwd, source), "utf8");
}

export async function readIndex(source, io) {
  const doc = JSON.parse(await readSource(source ?? INDEX_URL, io));
  if (!Array.isArray(doc?.plugins)) throw new Error("the market index has no plugins list");
  return doc;
}

export function parseReports(text) {
  const trimmed = text.trim();
  if (trimmed.startsWith("[")) return JSON.parse(trimmed);
  return trimmed.split("\n").filter((line) => line.trim()).flatMap((line) => {
    try {
      return [JSON.parse(line)];
    } catch {
      return [];
    }
  });
}

export async function readDownloads(fetchImpl, versions) {
  const wanted = new Map(versions.map((entry) => [entry.url, entry.version]));
  const counts = new Map();
  for (let page = 1; page <= PAGES; page += 1) {
    const list = JSON.parse(await fetchText(fetchImpl, `${RELEASES_URL}?per_page=100&page=${page}`, { headers: { accept: "application/vnd.github+json" } }));
    if (!Array.isArray(list)) throw new Error("GitHub did not answer with a list of releases");
    for (const release of list) {
      for (const asset of release.assets ?? []) {
        const version = wanted.get(asset.browser_download_url);
        if (version !== undefined && Number.isSafeInteger(asset.download_count)) counts.set(version, Math.max(0, asset.download_count - SELF_DOWNLOADS));
      }
    }
    if (list.length < 100 || counts.size === wanted.size) break;
  }
  return counts;
}
