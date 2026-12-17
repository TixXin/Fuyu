import type { ClipEntry } from "./clipboardSurface.ts";
import { DEMO_DESKTOP_ID } from "./demo/types.ts";
import {
  cacheAad,
  desktopDirName,
  desktopKeyName,
  desktopKeyNameFromDir,
  generateCacheKey,
  isValidCacheKey,
  openCachePayload,
  sealCachePayload,
  transcriptFileName,
  utf8ByteLength,
} from "./localCacheCrypto.ts";
import {
  DEFAULT_MAX_CACHE_BYTES,
  emptyIndex,
  isRecord,
  MAX_CACHED_CLIPBOARD,
  MAX_CACHED_MESSAGES,
  MAX_CACHED_SESSIONS,
  MAX_CACHED_TRANSCRIPTS,
  normalizeTranscriptMessages,
  parseDesktopIndex,
  sanitizeTextClipboard,
  validTime,
  type CachedClipboardSnapshot,
  type CachedSessionSnapshot,
  type CachedTranscriptSnapshot,
  type CacheFileBackend,
  type CacheKeyBackend,
  type DesktopIndex,
  type LocalCacheStats,
} from "./localCacheModel.ts";

export { DEFAULT_MAX_CACHE_BYTES, MAX_CACHED_CLIPBOARD, MAX_CACHED_MESSAGES, MAX_CACHED_SESSIONS, MAX_CACHED_TRANSCRIPTS } from "./localCacheModel.ts";
export type { CachedClipboardSnapshot, CachedSessionSnapshot, CachedTranscriptSnapshot, CacheFileBackend, CacheKeyBackend, LocalCacheStats } from "./localCacheModel.ts";

const INDEX_FILE = "index.enc";
const SESSIONS_FILE = "sessions.enc";
const CLIPBOARD_FILE = "clipboard.enc";
const INDEX_AAD = "fuyu-cache/v1|index-meta";
const INDEX_RESERVE_BYTES = 1024;

type StoredSessionsPayload<S> = { v: 1; syncedAt: number; sessions: S[] };
type StoredTranscriptPayload<M> = { v: 1; syncedAt: number; provider: string; sessionId: string; messages: M[]; hasMore: boolean };
type StoredClipboardPayload = { v: 1; syncedAt: number; items: ClipEntry[]; hidden: number };

export type LocalCacheOptions = {
  files: CacheFileBackend;
  keys: CacheKeyBackend;
  isDemo: () => boolean;
  now?: () => number;
  maxTotalBytes?: number;
};

export function createLocalCache(options: LocalCacheOptions) {
  const { files, keys, isDemo } = options;
  const now = options.now ?? Date.now;
  const maxTotalBytes = Math.max(2048, options.maxTotalBytes ?? DEFAULT_MAX_CACHE_BYTES);
  const clearedListeners = new Set<() => void>();
  const desktopClearedListeners = new Set<(desktopId: string) => void>();
  let queue: Promise<void> = Promise.resolve();

  function blocked(desktopId?: string | null): boolean {
    return isDemo() || (desktopId !== undefined && (!desktopId || desktopId === DEMO_DESKTOP_ID));
  }

  function serialize<T>(work: () => Promise<T>): Promise<T> {
    const run = queue.then(work, work);
    queue = run.then(() => undefined, () => undefined);
    return run;
  }

  async function readKeyByName(keyName: string): Promise<{ ok: true; key: string | null } | { ok: false }> {
    try {
      const key = await keys.read(keyName);
      return { ok: true, key: isValidCacheKey(key) ? key : null };
    } catch {
      return { ok: false };
    }
  }

  async function readKeyState(desktopId: string) {
    return readKeyByName(await desktopKeyName(desktopId));
  }

  async function ensureKey(desktopId: string): Promise<string | null> {
    const name = await desktopKeyName(desktopId);
    const state = await readKeyByName(name);
    if (!state.ok) return null;
    if (state.key) return state.key;
    const fresh = generateCacheKey();
    await keys.write(name, fresh);
    return fresh;
  }

  async function removeClipboardEntry(desktopId: string, dirName: string): Promise<void> {
    const state = await readKeyState(desktopId);
    if (!state.ok) return;
    await files.deleteFile(dirName, CLIPBOARD_FILE).catch(() => undefined);
    if (!state.key) return;
    const index = await readIndex(desktopId, dirName, state.key);
    delete index.clipboard;
    await writeIndex(desktopId, dirName, state.key, index).catch(() => undefined);
  }

  async function openAnyIndex(key: string, raw: string): Promise<DesktopIndex | null> {
    const opened = await openCachePayload<unknown>(key, INDEX_AAD, raw);
    if (isRecord(opened) && typeof opened.desktopId === "string") return parseDesktopIndex(opened, opened.desktopId);
    return null;
  }

  async function readIndex(desktopId: string, dirName: string, key: string): Promise<DesktopIndex> {
    const raw = await files.readText(dirName, INDEX_FILE).catch(() => null);
    if (!raw) return emptyIndex(desktopId);
    const opened = await openCachePayload<unknown>(key, INDEX_AAD, raw);
    if (!isRecord(opened) || opened.desktopId !== desktopId) return emptyIndex(desktopId);
    return parseDesktopIndex(opened, desktopId);
  }

  async function writeIndex(desktopId: string, dirName: string, key: string, index: DesktopIndex): Promise<void> {
    if (!index.sessions && !index.clipboard && index.transcripts.length === 0) {
      await files.deleteDir(dirName).catch(() => undefined);
      return;
    }
    await files.writeText(dirName, INDEX_FILE, await sealCachePayload(key, INDEX_AAD, index));
  }

  async function totalDiskBytes(): Promise<number> {
    const dirs = await files.listDirs().catch(() => []);
    let total = 0;
    for (const dir of dirs) {
      for (const item of await files.listFiles(dir).catch(() => [])) total += item.bytes;
    }
    return total;
  }

  async function enforceSizeLimit(protectedDir: string, protectedFile: string): Promise<void> {
    let total = await totalDiskBytes();
    if (total <= maxTotalBytes) return;
    type LoadedDir = { dir: string; key: string; index: DesktopIndex };
    const loaded: LoadedDir[] = [];
    for (const dir of await files.listDirs().catch(() => [])) {
      const keyName = desktopKeyNameFromDir(dir);
      if (!keyName) continue;
      const keyState = await readKeyByName(keyName);
      if (!keyState.ok) continue;
      const key = keyState.key;
      const raw = key ? await files.readText(dir, INDEX_FILE).catch(() => null) : null;
      const index = key && raw ? await openAnyIndex(key, raw) : null;
      if (!index || !key) {
        await files.deleteDir(dir).catch(() => undefined);
        continue;
      }
      loaded.push({ dir, key, index });
    }
    total = await totalDiskBytes();
    if (total <= maxTotalBytes) return;

    type Candidate = { priority: number; lastViewedAt: number; dir: LoadedDir; kind: "transcript" | "clipboard" | "sessions"; file: string };
    const candidates: Candidate[] = [];
    for (const entry of loaded) {
      for (const item of entry.index.transcripts) {
        if (entry.dir === protectedDir && item.file === protectedFile) continue;
        candidates.push({ priority: 0, lastViewedAt: item.lastViewedAt, dir: entry, kind: "transcript", file: item.file });
      }
      if (entry.index.clipboard && !(entry.dir === protectedDir && protectedFile === CLIPBOARD_FILE)) {
        candidates.push({ priority: 1, lastViewedAt: entry.index.clipboard.lastViewedAt, dir: entry, kind: "clipboard", file: CLIPBOARD_FILE });
      }
      if (entry.index.sessions && !(entry.dir === protectedDir && protectedFile === SESSIONS_FILE)) {
        candidates.push({ priority: 2, lastViewedAt: entry.index.sessions.lastViewedAt, dir: entry, kind: "sessions", file: SESSIONS_FILE });
      }
    }
    candidates.sort((a, b) => a.priority - b.priority || a.lastViewedAt - b.lastViewedAt);
    const dirty = new Set<LoadedDir>();
    for (const item of candidates) {
      if (total <= maxTotalBytes) break;
      await files.deleteFile(item.dir.dir, item.file).catch(() => undefined);
      if (item.kind === "transcript") item.dir.index.transcripts = item.dir.index.transcripts.filter((t) => t.file !== item.file);
      else if (item.kind === "clipboard") delete item.dir.index.clipboard;
      else delete item.dir.index.sessions;
      dirty.add(item.dir);
      total = await totalDiskBytes();
    }
    for (const entry of dirty) await writeIndex(entry.index.desktopId, entry.dir, entry.key, entry.index).catch(() => undefined);
  }

  return {
    onCleared(listener: () => void): () => void {
      clearedListeners.add(listener);
      return () => clearedListeners.delete(listener);
    },

    onDesktopCleared(listener: (desktopId: string) => void): () => void {
      desktopClearedListeners.add(listener);
      return () => desktopClearedListeners.delete(listener);
    },

    async readSessions<S = Record<string, unknown>>(desktopId: string): Promise<CachedSessionSnapshot<S> | null> {
      if (blocked(desktopId)) return null;
      const keyState = await readKeyState(desktopId);
      if (!keyState.ok || !keyState.key) return null;
      const raw = await files.readText(await desktopDirName(desktopId), SESSIONS_FILE).catch(() => null);
      if (!raw) return null;
      const opened = await openCachePayload<StoredSessionsPayload<S>>(keyState.key, cacheAad(desktopId, "sessions"), raw);
      if (!opened || opened.v !== 1 || !validTime(opened.syncedAt) || !Array.isArray(opened.sessions)) return null;
      return { syncedAt: opened.syncedAt, sessions: opened.sessions };
    },

    async saveSessions<S = Record<string, unknown>>(desktopId: string, sessions: readonly S[]): Promise<void> {
      if (blocked(desktopId)) return;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        const key = await ensureKey(desktopId);
        if (!key) return;
        const dirName = await desktopDirName(desktopId);
        const ts = now();
        const sealed = await sealCachePayload(key, cacheAad(desktopId, "sessions"), {
          v: 1,
          syncedAt: ts,
          sessions: sessions.slice(0, MAX_CACHED_SESSIONS),
        });
        const bytes = utf8ByteLength(sealed);
        if (bytes + INDEX_RESERVE_BYTES > maxTotalBytes) return;
        await files.writeText(dirName, SESSIONS_FILE, sealed);
        const index = await readIndex(desktopId, dirName, key);
        index.sessions = { syncedAt: ts, lastViewedAt: ts, bytes };
        await writeIndex(desktopId, dirName, key, index);
        await enforceSizeLimit(dirName, SESSIONS_FILE);
      });
    },

    async readTranscript<M extends { id: string; seq: number }>(
      desktopId: string,
      provider: string,
      sessionId: string,
    ): Promise<CachedTranscriptSnapshot<M> | null> {
      if (blocked(desktopId) || !provider || !sessionId) return null;
      const keyState = await readKeyState(desktopId);
      if (!keyState.ok || !keyState.key) return null;
      const key = keyState.key;
      const [dirName, fileName] = await Promise.all([desktopDirName(desktopId), transcriptFileName(provider, sessionId)]);
      const raw = await files.readText(dirName, fileName).catch(() => null);
      if (!raw) return null;
      const opened = await openCachePayload<StoredTranscriptPayload<M>>(key, cacheAad(desktopId, `transcript|${provider}|${sessionId}`), raw);
      if (!opened || opened.v !== 1 || !validTime(opened.syncedAt) || !Array.isArray(opened.messages)) return null;
      if (opened.provider !== provider || opened.sessionId !== sessionId) return null;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        const index = await readIndex(desktopId, dirName, key);
        const slot = index.transcripts.find((item) => item.file === fileName);
        if (!slot) return;
        slot.lastViewedAt = now();
        await writeIndex(desktopId, dirName, key, index).catch(() => undefined);
      });
      return { syncedAt: opened.syncedAt, provider: opened.provider, sessionId: opened.sessionId, messages: opened.messages, hasMore: opened.hasMore === true };
    },

    async saveTranscript<M extends { id: string; seq: number }>(
      desktopId: string,
      provider: string,
      sessionId: string,
      messages: readonly M[],
      hasMore: boolean,
    ): Promise<void> {
      if (blocked(desktopId) || !provider || !sessionId) return;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        const key = await ensureKey(desktopId);
        if (!key) return;
        const [dirName, fileName] = await Promise.all([desktopDirName(desktopId), transcriptFileName(provider, sessionId)]);
        const ts = now();
        const { trimmed, truncated } = normalizeTranscriptMessages(messages);
        let slice = trimmed;
        let more = hasMore || truncated;
        const aad = cacheAad(desktopId, `transcript|${provider}|${sessionId}`);
        let sealed = await sealCachePayload(key, aad, { v: 1, syncedAt: ts, provider, sessionId, messages: slice, hasMore: more });
        let bytes = utf8ByteLength(sealed);
        while (bytes + INDEX_RESERVE_BYTES > maxTotalBytes && slice.length > 1) {
          slice = slice.slice(Math.ceil(slice.length / 2));
          more = true;
          sealed = await sealCachePayload(key, aad, { v: 1, syncedAt: ts, provider, sessionId, messages: slice, hasMore: more });
          bytes = utf8ByteLength(sealed);
        }
        if (bytes + INDEX_RESERVE_BYTES > maxTotalBytes) return;
        await files.writeText(dirName, fileName, sealed);
        const index = await readIndex(desktopId, dirName, key);
        index.transcripts = index.transcripts.filter((item) => item.file !== fileName);
        index.transcripts.push({ file: fileName, provider, sessionId, syncedAt: ts, lastViewedAt: ts, bytes });
        index.transcripts.sort((a, b) => b.lastViewedAt - a.lastViewedAt);
        while (index.transcripts.length > MAX_CACHED_TRANSCRIPTS) {
          const evicted = index.transcripts.pop();
          if (evicted) await files.deleteFile(dirName, evicted.file).catch(() => undefined);
        }
        await writeIndex(desktopId, dirName, key, index);
        await enforceSizeLimit(dirName, fileName);
      });
    },

    async readClipboard(desktopId: string): Promise<CachedClipboardSnapshot | null> {
      if (blocked(desktopId)) return null;
      const keyState = await readKeyState(desktopId);
      if (!keyState.ok || !keyState.key) return null;
      const raw = await files.readText(await desktopDirName(desktopId), CLIPBOARD_FILE).catch(() => null);
      if (!raw) return null;
      const opened = await openCachePayload<StoredClipboardPayload>(keyState.key, cacheAad(desktopId, "clipboard"), raw);
      if (!opened || opened.v !== 1 || !validTime(opened.syncedAt) || !Array.isArray(opened.items)) return null;
      const hidden = typeof opened.hidden === "number" && Number.isFinite(opened.hidden) && opened.hidden >= 0 ? opened.hidden : 0;
      return { syncedAt: opened.syncedAt, items: sanitizeTextClipboard(opened.items), hidden };
    },

    async saveClipboard(desktopId: string, items: readonly ClipEntry[], hidden: number): Promise<void> {
      if (blocked(desktopId)) return;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        const textItems = sanitizeTextClipboard(items);
        const dirName = await desktopDirName(desktopId);
        if (textItems.length === 0) {
          await removeClipboardEntry(desktopId, dirName);
          return;
        }
        const key = await ensureKey(desktopId);
        if (!key) return;
        const ts = now();
        const safeHidden = Number.isFinite(hidden) && hidden > 0 ? Math.floor(hidden) : 0;
        const sealed = await sealCachePayload(key, cacheAad(desktopId, "clipboard"), { v: 1, syncedAt: ts, items: textItems, hidden: safeHidden });
        const bytes = utf8ByteLength(sealed);
        if (bytes + INDEX_RESERVE_BYTES > maxTotalBytes) return;
        await files.writeText(dirName, CLIPBOARD_FILE, sealed);
        const index = await readIndex(desktopId, dirName, key);
        index.clipboard = { syncedAt: ts, lastViewedAt: ts, bytes };
        await writeIndex(desktopId, dirName, key, index);
        await enforceSizeLimit(dirName, CLIPBOARD_FILE);
      });
    },

    async clearClipboard(desktopId: string): Promise<void> {
      if (blocked(desktopId)) return;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        await removeClipboardEntry(desktopId, await desktopDirName(desktopId));
      });
    },

    async clearDesktop(desktopId: string): Promise<void> {
      if (blocked(desktopId)) return;
      await serialize(async () => {
        if (blocked(desktopId)) return;
        const [dirName, keyName] = await Promise.all([desktopDirName(desktopId), desktopKeyName(desktopId)]);
        await files.deleteDir(dirName).catch(() => undefined);
        await keys.remove(keyName).catch(() => undefined);
      });
      for (const listener of desktopClearedListeners) listener(desktopId);
    },

    async clearAll(extraDesktopIds: readonly string[] = []): Promise<void> {
      if (isDemo()) return;
      await serialize(async () => {
        if (isDemo()) return;
        const keyNames = new Set<string>();
        for (const dir of await files.listDirs().catch(() => [])) {
          const fromDir = desktopKeyNameFromDir(dir);
          if (fromDir) keyNames.add(fromDir);
        }
        for (const id of extraDesktopIds) {
          if (id && id !== DEMO_DESKTOP_ID) keyNames.add(await desktopKeyName(id));
        }
        await files.deleteRoot().catch(() => undefined);
        await Promise.all([...keyNames].map((key) => keys.remove(key).catch(() => undefined)));
      });
      for (const listener of clearedListeners) listener();
    },

    async stats(): Promise<LocalCacheStats> {
      if (isDemo()) return { bytes: 0, desktops: 0, transcripts: 0 };
      let bytes = 0;
      let transcripts = 0;
      let desktops = 0;
      for (const dir of await files.listDirs().catch(() => [])) {
        const list = await files.listFiles(dir).catch(() => []);
        if (list.length === 0) continue;
        desktops += 1;
        for (const item of list) {
          bytes += item.bytes;
          if (item.name.startsWith("t-") && item.name.endsWith(".enc")) transcripts += 1;
        }
      }
      return { bytes, desktops, transcripts };
    },
  };
}

export type LocalCacheEngine = ReturnType<typeof createLocalCache>;
