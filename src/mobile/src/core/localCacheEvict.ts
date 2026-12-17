import { desktopKeyNameFromDir } from "./localCacheCrypto.ts";
import type { CacheFileBackend, DesktopIndex } from "./localCacheModel.ts";

export type EvictIndexOps = {
  files: CacheFileBackend;
  maxTotalBytes: number;
  indexFile: string;
  sessionsFile: string;
  clipboardFile: string;
  usageFile: string;
  readKeyByName: (keyName: string) => Promise<{ ok: true; key: string | null } | { ok: false }>;
  openAnyIndex: (key: string, raw: string) => Promise<DesktopIndex | null>;
  writeIndex: (desktopId: string, dirName: string, key: string, index: DesktopIndex) => Promise<void>;
};

async function totalDiskBytes(files: CacheFileBackend): Promise<number> {
  const dirs = await files.listDirs().catch(() => []);
  let total = 0;
  for (const dir of dirs) {
    for (const item of await files.listFiles(dir).catch(() => [])) total += item.bytes;
  }
  return total;
}

export async function enforceCacheSizeLimit(
  ops: EvictIndexOps,
  protectedDir: string,
  protectedFile: string,
): Promise<void> {
  let total = await totalDiskBytes(ops.files);
  if (total <= ops.maxTotalBytes) return;
  type LoadedDir = { dir: string; key: string; index: DesktopIndex };
  const loaded: LoadedDir[] = [];
  for (const dir of await ops.files.listDirs().catch(() => [])) {
    const keyName = desktopKeyNameFromDir(dir);
    if (!keyName) continue;
    const keyState = await ops.readKeyByName(keyName);
    if (!keyState.ok) continue;
    const key = keyState.key;
    const raw = key ? await ops.files.readText(dir, ops.indexFile).catch(() => null) : null;
    const index = key && raw ? await ops.openAnyIndex(key, raw) : null;
    if (!index || !key) {
      await ops.files.deleteDir(dir).catch(() => undefined);
      continue;
    }
    loaded.push({ dir, key, index });
  }
  total = await totalDiskBytes(ops.files);
  if (total <= ops.maxTotalBytes) return;

  type Candidate = {
    priority: number;
    lastViewedAt: number;
    dir: LoadedDir;
    kind: "transcript" | "clipboard" | "usage" | "sessions";
    file: string;
  };
  const candidates: Candidate[] = [];
  for (const entry of loaded) {
    for (const item of entry.index.transcripts) {
      if (entry.dir === protectedDir && item.file === protectedFile) continue;
      candidates.push({ priority: 0, lastViewedAt: item.lastViewedAt, dir: entry, kind: "transcript", file: item.file });
    }
    if (entry.index.clipboard && !(entry.dir === protectedDir && protectedFile === ops.clipboardFile)) {
      candidates.push({ priority: 1, lastViewedAt: entry.index.clipboard.lastViewedAt, dir: entry, kind: "clipboard", file: ops.clipboardFile });
    }
    if (entry.index.usage && !(entry.dir === protectedDir && protectedFile === ops.usageFile)) {
      candidates.push({ priority: 2, lastViewedAt: entry.index.usage.lastViewedAt, dir: entry, kind: "usage", file: ops.usageFile });
    }
    if (entry.index.sessions && !(entry.dir === protectedDir && protectedFile === ops.sessionsFile)) {
      candidates.push({ priority: 3, lastViewedAt: entry.index.sessions.lastViewedAt, dir: entry, kind: "sessions", file: ops.sessionsFile });
    }
  }
  candidates.sort((a, b) => a.priority - b.priority || a.lastViewedAt - b.lastViewedAt);
  const dirty = new Set<LoadedDir>();
  for (const item of candidates) {
    if (total <= ops.maxTotalBytes) break;
    await ops.files.deleteFile(item.dir.dir, item.file).catch(() => undefined);
    if (item.kind === "transcript") item.dir.index.transcripts = item.dir.index.transcripts.filter((t) => t.file !== item.file);
    else if (item.kind === "clipboard") delete item.dir.index.clipboard;
    else if (item.kind === "usage") delete item.dir.index.usage;
    else delete item.dir.index.sessions;
    dirty.add(item.dir);
    total = await totalDiskBytes(ops.files);
  }
  for (const entry of dirty) await ops.writeIndex(entry.index.desktopId, entry.dir, entry.key, entry.index).catch(() => undefined);
}
