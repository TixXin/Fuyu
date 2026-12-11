import { compareVersions } from "@fuyu/plugin-market";

export function versionRows(plugin, downloads) {
  const total = downloads ? [...downloads.values()].reduce((sum, count) => sum + count, 0) : 0;
  return [...plugin.versions].sort((a, b) => compareVersions(b.version, a.version)).map((entry) => {
    const count = downloads ? (downloads.get(entry.version) ?? 0) : null;
    return {
      version: entry.version,
      publishedAt: entry.publishedAt ?? null,
      engines: entry.engines?.fuyu ?? null,
      downloads: count,
      share: count !== null && total > 0 ? Math.round((count / total) * 100) : null,
    };
  });
}

const bump = (map, key) => map.set(key, (map.get(key) ?? 0) + 1);
const sorted = (map) => [...map].map(([key, count]) => ({ key, count })).sort((a, b) => b.count - a.count || (a.key < b.key ? -1 : 1));

export function aggregateErrors(entries, name) {
  const mine = entries.filter((entry) => entry && entry.plugin === name && typeof entry.code === "string");
  const byCode = new Map();
  const byVersion = new Map();
  const byOs = new Map();
  for (const entry of mine) {
    bump(byCode, entry.code);
    bump(byVersion, String(entry.version ?? "?"));
    bump(byOs, String(entry.os ?? "?"));
  }
  return { total: mine.length, byCode: sorted(byCode), byVersion: sorted(byVersion), byOs: sorted(byOs) };
}
