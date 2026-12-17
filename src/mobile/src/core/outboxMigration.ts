import {
  isValidCacheKey,
  openCachePayload,
  sealCachePayload,
} from "./localCacheCrypto.ts";
import { OUTBOX_AAD, OUTBOX_KEY_NAME } from "./outboxPersistence.ts";

export const OUTBOX_FILES_DIR = "files";

export type OutboxMigrationResult =
  | { status: "noop" }
  | { status: "migrated"; entries: number; filesCopied: number }
  | { status: "cleaned" }
  | { status: "aborted-keychain-error" };

export type OutboxMigrationBackend = {
  oldFilesDirUri: string;
  newFilesDirUri: string;
  hasOldLocation(): Promise<boolean>;
  readOldEncrypted(): Promise<string | null>;
  readNewEncrypted(): Promise<string | null>;
  writeNewEncrypted(content: string): Promise<void>;
  listOldAttachmentFiles(): Promise<readonly string[]>;
  hasNewAttachmentFile(name: string): Promise<boolean>;
  copyOldAttachmentToNew(name: string): Promise<void>;
  deleteOldEncrypted(): Promise<void>;
  deleteOldAttachmentFile(name: string): Promise<void>;
  deleteOldRootIfEmpty(): Promise<void>;
  readKey(name: string): Promise<string | null>;
  writeKey(name: string, value: string): Promise<void>;
};

export function shouldUsePersistentOutboxDir(platformOs: string, canExcludeFromBackup = false): boolean {
  if (platformOs === "android") return true;
  if (platformOs === "ios") return canExcludeFromBackup;
  return false;
}

function normalizeDirUri(uri: string): string {
  if (!uri) return "";
  return uri.endsWith("/") ? uri : `${uri}/`;
}

function isSafeChildName(name: string): boolean {
  return Boolean(name) && !name.includes("/") && !name.includes("\\") && name !== "." && name !== ".." && !name.includes("..");
}

export function rewriteAttachmentUris(
  entries: readonly unknown[],
  oldFilesDirUri: string,
  newFilesDirUri: string,
): unknown[] {
  const oldRoot = normalizeDirUri(oldFilesDirUri);
  const newRoot = normalizeDirUri(newFilesDirUri);
  if (!oldRoot || !newRoot || oldRoot === newRoot) return [...entries];
  return entries.map((item) => {
    if (!item || typeof item !== "object") return item;
    const record = item as { attachments?: unknown };
    if (!Array.isArray(record.attachments)) return item;
    const attachments = record.attachments.map((att) => {
      if (!att || typeof att !== "object") return att;
      const attRec = att as { uri?: unknown };
      if (typeof attRec.uri !== "string" || !attRec.uri.startsWith(oldRoot)) return att;
      const leaf = attRec.uri.slice(oldRoot.length);
      if (!isSafeChildName(leaf)) return att;
      return { ...attRec, uri: `${newRoot}${leaf}` };
    });
    return { ...record, attachments };
  });
}

export function mergeOutboxEntries(primary: readonly unknown[], secondary: readonly unknown[]): unknown[] {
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

async function openEntries(key: string, raw: string | null): Promise<unknown[]> {
  if (!raw) return [];
  const opened = await openCachePayload<unknown>(key, OUTBOX_AAD, raw);
  return Array.isArray(opened) ? opened : [];
}

export async function migrateOutboxLocation(backend: OutboxMigrationBackend): Promise<OutboxMigrationResult> {
  if (!(await backend.hasOldLocation())) return { status: "noop" };

  const oldRaw = await backend.readOldEncrypted();
  const oldFiles = (await backend.listOldAttachmentFiles()).filter(isSafeChildName);

  if (oldRaw === null) {
    for (const name of oldFiles) await backend.deleteOldAttachmentFile(name);
    await backend.deleteOldRootIfEmpty();
    return { status: "cleaned" };
  }

  let key: string | null;
  try {
    const rawKey = await backend.readKey(OUTBOX_KEY_NAME);
    key = isValidCacheKey(rawKey) ? rawKey : null;
  } catch {
    return { status: "aborted-keychain-error" };
  }

  let filesCopied = 0;
  let migratedEntries = 0;

  if (key) {
    const oldEntries = await openEntries(key, oldRaw);
    if (oldEntries.length > 0) {
      for (const name of oldFiles) {
        if (await backend.hasNewAttachmentFile(name)) continue;
        await backend.copyOldAttachmentToNew(name);
        filesCopied += 1;
      }
      const newRaw = await backend.readNewEncrypted();
      const newEntries = await openEntries(key, newRaw);
      const rewrittenOld = rewriteAttachmentUris(oldEntries, backend.oldFilesDirUri, backend.newFilesDirUri);
      const merged = mergeOutboxEntries(newEntries, rewrittenOld);
      const sealed = await sealCachePayload(key, OUTBOX_AAD, merged);
      await backend.writeNewEncrypted(sealed);
      migratedEntries = merged.length;
    }
  }

  await backend.deleteOldEncrypted();
  for (const name of oldFiles) await backend.deleteOldAttachmentFile(name);
  await backend.deleteOldRootIfEmpty();

  return migratedEntries > 0 || filesCopied > 0
    ? { status: "migrated", entries: migratedEntries, filesCopied }
    : { status: "cleaned" };
}
