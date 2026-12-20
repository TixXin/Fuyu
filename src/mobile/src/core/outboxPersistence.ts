import {
  generateCacheKey,
  isValidCacheKey,
  openCachePayload,
  sealCachePayload,
} from "./localCacheCrypto.ts";
import type { OutboxEntry } from "./outbox.ts";

export const OUTBOX_DIR_NAME = "fuyu-outbox-v1";
export const OUTBOX_ENC_FILE = "fuyu-outbox.enc";
export const OUTBOX_LEGACY_FILE = "fuyu-outbox.json";
export const OUTBOX_KEY_NAME = "fuyu.outbox.key.v1";
export const OUTBOX_AAD = "fuyu-outbox/v1|entries";

export type OutboxStorageBackend = {
  migrateBeforeRead?: () => Promise<void>;
  canRemoveKeyOnEmpty?: () => boolean;
  readEncrypted(): Promise<string | null>;
  writeEncrypted(content: string): Promise<void>;
  deleteEncrypted(): Promise<void>;
  readLegacy(): Promise<string | null>;
  deleteLegacy(): Promise<void>;
  readKey(name: string): Promise<string | null>;
  writeKey(name: string, value: string): Promise<void>;
  removeKey(name: string): Promise<void>;
};

function parseLegacyArray(raw: string): unknown[] | null {
  try {
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function mergeEntries(primary: unknown[], secondary: unknown[]): unknown[] {
  const seen = new Set<string>();
  const merged: unknown[] = [];
  for (const list of [primary, secondary]) {
    for (const item of list) {
      const id = typeof (item as { id?: unknown } | null)?.id === "string" ? (item as { id: string }).id : null;
      if (id) {
        if (seen.has(id)) continue;
        seen.add(id);
      }
      merged.push(item);
    }
  }
  return merged;
}

export function createOutboxStore(backend: OutboxStorageBackend) {
  let queue: Promise<void> = Promise.resolve();

  function serialize<T>(work: () => Promise<T>): Promise<T> {
    const run = queue.then(work, work);
    queue = run.then(() => undefined, () => undefined);
    return run;
  }

  async function readKeyState(): Promise<{ ok: true; key: string | null } | { ok: false }> {
    try {
      const key = await backend.readKey(OUTBOX_KEY_NAME);
      return { ok: true, key: isValidCacheKey(key) ? key : null };
    } catch {
      return { ok: false };
    }
  }

  async function ensureKey(): Promise<string | null> {
    const state = await readKeyState();
    if (!state.ok) return null;
    if (state.key) return state.key;
    const fresh = generateCacheKey();
    await backend.writeKey(OUTBOX_KEY_NAME, fresh);
    return fresh;
  }

  async function writeEntriesNow(entries: readonly unknown[]): Promise<boolean> {
    if (!entries.length) {
      const state = await readKeyState();
      if (!state.ok) return false;
      await backend.deleteEncrypted().catch(() => undefined);
      if (!backend.canRemoveKeyOnEmpty || backend.canRemoveKeyOnEmpty()) {
        await backend.removeKey(OUTBOX_KEY_NAME).catch(() => undefined);
      }
      return true;
    }
    const key = await ensureKey();
    if (!key) return false;
    const sealed = await sealCachePayload(key, OUTBOX_AAD, entries);
    await backend.writeEncrypted(sealed);
    return true;
  }

  async function readEncryptedNow(): Promise<{ ok: true; entries: unknown[] } | { ok: false }> {
    const raw = await backend.readEncrypted().catch(() => null);
    if (!raw) return { ok: true, entries: [] };
    const state = await readKeyState();
    if (!state.ok) return { ok: false };
    if (!state.key) return { ok: true, entries: [] };
    const opened = await openCachePayload<unknown>(state.key, OUTBOX_AAD, raw);
    return { ok: true, entries: Array.isArray(opened) ? opened : [] };
  }

  return {
    read(): Promise<unknown> {
      return serialize(async () => {
        if (backend.migrateBeforeRead) await backend.migrateBeforeRead().catch(() => undefined);
        const current = await readEncryptedNow();
        if (!current.ok) return [];
        const legacyRaw = await backend.readLegacy().catch(() => null);
        if (legacyRaw === null) return current.entries;
        const legacyEntries = parseLegacyArray(legacyRaw);
        if (!legacyEntries || !legacyEntries.length) {
          await backend.deleteLegacy().catch(() => undefined);
          return current.entries;
        }
        const merged = mergeEntries(current.entries, legacyEntries);
        try {
          const wrote = await writeEntriesNow(merged);
          if (wrote) await backend.deleteLegacy().catch(() => undefined);
        } catch {
          return merged;
        }
        return merged;
      });
    },

    write(entries: OutboxEntry[]): Promise<void> {
      const snapshot = entries.map((entry) => ({
        ...entry,
        params: { ...entry.params },
        ...(entry.attachments ? { attachments: entry.attachments.map((att) => ({ ...att })) } : {}),
      }));
      return serialize(async () => {
        try {
          const wrote = await writeEntriesNow(snapshot);
          if (wrote && !snapshot.length) await backend.deleteLegacy().catch(() => undefined);
        } catch {
          return;
        }
      });
    },

    ensureKey(): Promise<string | null> {
      return serialize(async () => {
        try {
          return await ensureKey();
        } catch {
          return null;
        }
      });
    },

    readKey(): Promise<string | null> {
      return serialize(async () => {
        const state = await readKeyState();
        return state.ok ? state.key : null;
      });
    },

    flush(): Promise<void> {
      return queue;
    },
  };
}
