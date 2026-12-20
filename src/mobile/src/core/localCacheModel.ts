import type { ClipEntry } from "./clipboardSurface.ts";

export const MAX_CACHED_TRANSCRIPTS = 20;
export const MAX_CACHED_MESSAGES = 200;
export const MAX_CACHED_CLIPBOARD = 50;
export const MAX_CACHED_SESSIONS = 500;
export const DEFAULT_MAX_CACHE_BYTES = 16 * 1024 * 1024;

export type CacheFileBackend = {
  listDirs(): Promise<string[]>;
  listFiles(dirName: string): Promise<{ name: string; bytes: number }[]>;
  readText(dirName: string, fileName: string): Promise<string | null>;
  writeText(dirName: string, fileName: string, content: string): Promise<number>;
  deleteFile(dirName: string, fileName: string): Promise<void>;
  deleteDir(dirName: string): Promise<void>;
  deleteRoot(): Promise<void>;
};

export type CacheKeyBackend = {
  read(key: string): Promise<string | null>;
  write(key: string, value: string): Promise<void>;
  remove(key: string): Promise<void>;
};

export type CachedSessionSnapshot<S = Record<string, unknown>> = {
  syncedAt: number;
  sessions: S[];
};

export type CachedTranscriptSnapshot<M = { id: string; seq: number }> = {
  syncedAt: number;
  provider: string;
  sessionId: string;
  messages: M[];
  hasMore: boolean;
};

export type CachedClipboardSnapshot = {
  syncedAt: number;
  items: ClipEntry[];
  hidden: number;
};

export type CachedUsageSnapshot<U = unknown> = {
  syncedAt: number;
  payload: U;
};

export type LocalCacheStats = {
  bytes: number;
  desktops: number;
  transcripts: number;
};

export type SlotMeta = {
  syncedAt: number;
  lastViewedAt: number;
  bytes: number;
};

export type TranscriptSlotMeta = SlotMeta & {
  file: string;
  provider: string;
  sessionId: string;
};

export type DesktopIndex = {
  v: 1;
  desktopId: string;
  sessions?: SlotMeta;
  clipboard?: SlotMeta;
  usage?: SlotMeta;
  transcripts: TranscriptSlotMeta[];
};

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function validTime(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value) && value > 0;
}

export function sanitizeTextClipboard(items: readonly ClipEntry[]): ClipEntry[] {
  const out: ClipEntry[] = [];
  for (const item of items) {
    if (!item || item.kind !== "text" || typeof item.id !== "string" || !item.id || typeof item.text !== "string") continue;
    out.push({
      id: item.id,
      text: item.text,
      truncated: item.truncated === true,
      copiedAt: typeof item.copiedAt === "number" && Number.isFinite(item.copiedAt) ? item.copiedAt : 0,
      favorite: item.favorite === true,
      kind: "text",
    });
    if (out.length >= MAX_CACHED_CLIPBOARD) break;
  }
  return out;
}

export function normalizeTranscriptMessages<M extends { id: string; seq: number }>(
  messages: readonly M[],
): { trimmed: M[]; truncated: boolean } {
  const byId = new Map<string, M>();
  for (const item of messages) {
    if (item && typeof item.id === "string" && typeof item.seq === "number" && Number.isFinite(item.seq)) {
      byId.set(item.id, item);
    }
  }
  const sorted = [...byId.values()].sort((a, b) => a.seq - b.seq);
  if (sorted.length <= MAX_CACHED_MESSAGES) return { trimmed: sorted, truncated: false };
  return { trimmed: sorted.slice(-MAX_CACHED_MESSAGES), truncated: true };
}

export function emptyIndex(desktopId: string): DesktopIndex {
  return { v: 1, desktopId, transcripts: [] };
}

export function parseDesktopIndex(raw: unknown, desktopId: string): DesktopIndex {
  if (!isRecord(raw) || raw.v !== 1 || raw.desktopId !== desktopId) return emptyIndex(desktopId);
  const readSlot = (value: unknown): SlotMeta | undefined => {
    if (!isRecord(value) || !validTime(value.syncedAt) || !validTime(value.lastViewedAt)) return undefined;
    const bytes = typeof value.bytes === "number" && Number.isFinite(value.bytes) && value.bytes >= 0 ? value.bytes : 0;
    return { syncedAt: value.syncedAt, lastViewedAt: value.lastViewedAt, bytes };
  };
  const transcripts: TranscriptSlotMeta[] = [];
  if (Array.isArray(raw.transcripts)) {
    for (const item of raw.transcripts) {
      const slot = readSlot(item);
      if (!slot || !isRecord(item)) continue;
      if (typeof item.file !== "string" || typeof item.provider !== "string" || typeof item.sessionId !== "string") continue;
      transcripts.push({ ...slot, file: item.file, provider: item.provider, sessionId: item.sessionId });
    }
  }
  return {
    v: 1,
    desktopId,
    sessions: readSlot(raw.sessions),
    clipboard: readSlot(raw.clipboard),
    usage: readSlot(raw.usage),
    transcripts,
  };
}
