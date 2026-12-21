import { connection } from "./connection.ts";
import { isDemoMode } from "./demoGuard.ts";
import { createLocalCache, type CachedSessionSnapshot, type CachedUsageSnapshot } from "./localCacheEngine.ts";
import { LOCAL_CACHE_SUPPORTED, nativeCacheFiles, nativeCacheKeys } from "./localCacheStore.ts";
import { mobileUsagePrefs } from "./usagePrefs.ts";

export { LOCAL_CACHE_SUPPORTED } from "./localCacheStore.ts";
export type { CachedClipboardSnapshot, CachedSessionSnapshot, CachedTranscriptSnapshot, CachedUsageSnapshot, LocalCacheStats } from "./localCacheEngine.ts";

type MinimalSession = {
  provider: string;
  sessionId: string;
  title?: string | null;
  cwd?: string | null;
  remoteHost?: string | null;
  light?: string;
};

const engine = createLocalCache({
  files: nativeCacheFiles,
  keys: nativeCacheKeys,
  isDemo: isDemoMode,
});

const sessionMemory = new Map<string, CachedSessionSnapshot<MinimalSession>>();
const usageMemory = new Map<string, CachedUsageSnapshot<unknown>>();

function rememberSessions<S>(desktopId: string, snap: CachedSessionSnapshot<S>): void {
  if (isDemoMode()) return;
  sessionMemory.set(desktopId, snap as CachedSessionSnapshot<MinimalSession>);
}

function rememberUsage<U>(desktopId: string, snap: CachedUsageSnapshot<U>): void {
  if (isDemoMode()) return;
  usageMemory.set(desktopId, snap);
}

engine.onCleared(() => {
  sessionMemory.clear();
  usageMemory.clear();
});

engine.onDesktopCleared((desktopId) => {
  sessionMemory.delete(desktopId);
  usageMemory.delete(desktopId);
});

export const localCache = {
  supported: LOCAL_CACHE_SUPPORTED,
  onCleared: engine.onCleared,
  onDesktopCleared: engine.onDesktopCleared,
  stats: engine.stats,
  readClipboard: engine.readClipboard,
  saveClipboard: engine.saveClipboard,
  clearClipboard: engine.clearClipboard,
  readTranscript: engine.readTranscript,
  saveTranscript: engine.saveTranscript,
  clearDesktop: engine.clearDesktop,

  async readSessions<S>(desktopId: string): Promise<CachedSessionSnapshot<S> | null> {
    if (isDemoMode()) return null;
    const snap = await engine.readSessions<S>(desktopId);
    if (snap) rememberSessions(desktopId, snap);
    return snap;
  },

  async saveSessions<S>(desktopId: string, sessions: readonly S[]): Promise<void> {
    if (isDemoMode()) return;
    rememberSessions(desktopId, { syncedAt: Date.now(), sessions: [...sessions] });
    await engine.saveSessions(desktopId, sessions);
  },

  cachedSession(desktopId: string | null, provider: string, sessionId: string): MinimalSession | null {
    if (!desktopId || isDemoMode()) return null;
    const snap = sessionMemory.get(desktopId);
    if (!snap) return null;
    return snap.sessions.find((item) => item.provider === provider && item.sessionId === sessionId) ?? null;
  },

  async readUsage<U = unknown>(desktopId: string): Promise<CachedUsageSnapshot<U> | null> {
    if (isDemoMode()) return null;
    const snap = await engine.readUsage<U>(desktopId);
    if (snap) rememberUsage(desktopId, snap);
    return snap;
  },

  async saveUsage<U = unknown>(desktopId: string, payload: U): Promise<void> {
    if (isDemoMode()) return;
    rememberUsage(desktopId, { syncedAt: Date.now(), payload });
    await engine.saveUsage(desktopId, payload);
  },

  cachedUsage<U = unknown>(desktopId: string | null): CachedUsageSnapshot<U> | null {
    if (!desktopId || isDemoMode()) return null;
    return (usageMemory.get(desktopId) as CachedUsageSnapshot<U> | undefined) ?? null;
  },

  clearAll(): Promise<void> {
    if (isDemoMode()) return Promise.resolve();
    const ids = connection.snapshot().computers.map((item) => item.id);
    return engine.clearAll(ids);
  },
};

let started = false;

export function startLocalCache(): void {
  if (started) return;
  started = true;
  connection.onForget((id) =>
    Promise.all([localCache.clearDesktop(id), mobileUsagePrefs.forgetDesktop(id)]).then(() => undefined),
  );
}
