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

  async function readExistingKey(): Promise<string | null> {
    const key = await backend.readKey(OUTBOX_KEY_NAME).catch(() => null);
    return isValidCacheKey(key) ? key : null;
  }

  async function ensureKey(): Promise<string> {
    const existing = await readExistingKey();
    if (existing) return existing;
    const fresh = generateCacheKey();
    await backend.writeKey(OUTBOX_KEY_NAME, fresh);
    return fresh;
  }

  async function writeEntriesNow(entries: readonly unknown[]): Promise<void> {
    if (!entries.length) {
      await backend.deleteEncrypted().catch(() => undefined);
      return;
    }
    const key = await ensureKey();
    const sealed = await sealCachePayload(key, OUTBOX_AAD, entries);
    await backend.writeEncrypted(sealed);
  }

  async function readEncryptedNow(): Promise<unknown[]> {
    const raw = await backend.readEncrypted().catch(() => null);
    if (!raw) return [];
    const key = await readExistingKey();
    if (!key) return [];
    const opened = await openCachePayload<unknown>(key, OUTBOX_AAD, raw);
    return Array.isArray(opened) ? opened : [];
  }

  return {
    read(): Promise<unknown> {
      return serialize(async () => {
        const current = await readEncryptedNow();
        const legacyRaw = await backend.readLegacy().catch(() => null);
        if (legacyRaw === null) return current;
        const legacyEntries = parseLegacyArray(legacyRaw);
        if (!legacyEntries || !legacyEntries.length) {
          await backend.deleteLegacy().catch(() => undefined);
          return current;
        }
        const merged = mergeEntries(current, legacyEntries);
        try {
          await writeEntriesNow(merged);
          await backend.deleteLegacy().catch(() => undefined);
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
          await writeEntriesNow(snapshot);
          if (!snapshot.length) await backend.deleteLegacy().catch(() => undefined);
        } catch {
          return;
        }
      });
    },

    flush(): Promise<void> {
      return queue;
    },
  };
}
