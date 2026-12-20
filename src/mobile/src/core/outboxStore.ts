import { Directory, File, Paths } from "expo-file-system";
import { Platform } from "react-native";
import type { OutboxEntry } from "./outbox.ts";
import {
  migrateOutboxLocation,
  OUTBOX_FILES_DIR,
  shouldUsePersistentOutboxDir,
} from "./outboxMigration.ts";
import {
  createOutboxStore,
  OUTBOX_DIR_NAME,
  OUTBOX_ENC_FILE,
  OUTBOX_LEGACY_FILE,
  type OutboxStorageBackend,
} from "./outboxPersistence.ts";
import { fuyuPush } from "./pushNative.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

const SUPPORTED = Platform.OS !== "web";
let iosBackupExcluded = false;
let iosExclusionChecked = Platform.OS !== "ios";

async function ensureIosBackupExcluded(): Promise<boolean> {
  if (Platform.OS !== "ios") return false;
  if (iosExclusionChecked) return iosBackupExcluded;
  iosExclusionChecked = true;
  if (typeof fuyuPush?.excludeFromBackup !== "function") {
    iosBackupExcluded = false;
    return false;
  }
  const target = new Directory(Paths.document, OUTBOX_DIR_NAME);
  try {
    iosBackupExcluded = (await fuyuPush.excludeFromBackup(target.uri)) === true;
  } catch {
    iosBackupExcluded = false;
  }
  return iosBackupExcluded;
}

function isPersistentOutboxEnabled(): boolean {
  return shouldUsePersistentOutboxDir(Platform.OS, iosBackupExcluded);
}

export function legacyCacheOutboxDir(): Directory {
  return new Directory(Paths.cache, OUTBOX_DIR_NAME);
}

export function outboxRootDir(): Directory {
  return new Directory(isPersistentOutboxEnabled() ? Paths.document : Paths.cache, OUTBOX_DIR_NAME);
}

function encryptedFile(dir: Directory): File {
  return new File(dir, OUTBOX_ENC_FILE);
}

function legacyFile(): File {
  return new File(Paths.document, OUTBOX_LEGACY_FILE);
}

async function writeTextAtomically(dir: Directory, name: string, content: string): Promise<void> {
  if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
  const tmp = new File(dir, `${name}.tmp`);
  if (tmp.exists) tmp.delete();
  tmp.create({ intermediates: true, overwrite: true });
  try {
    await tmp.write(content);
    await tmp.move(new File(dir, name), { overwrite: true });
  } catch (error) {
    try {
      if (tmp.exists) tmp.delete();
    } catch {
      undefined;
    }
    throw error;
  }
}

let migrationCompleted = false;

async function migrateCacheToPersistentIfNeeded(): Promise<void> {
  if (!SUPPORTED || migrationCompleted) return;
  if (Platform.OS === "ios") {
    await ensureIosBackupExcluded();
  }
  if (!isPersistentOutboxEnabled()) {
    migrationCompleted = true;
    return;
  }
  const oldRoot = legacyCacheOutboxDir();
  const newRoot = outboxRootDir();
  const oldFilesDir = new Directory(oldRoot, OUTBOX_FILES_DIR);
  const newFilesDir = new Directory(newRoot, OUTBOX_FILES_DIR);
  const result = await migrateOutboxLocation({
    oldFilesDirUri: oldFilesDir.uri,
    newFilesDirUri: newFilesDir.uri,
    async hasOldLocation() {
      return oldRoot.exists;
    },
    async readOldEncrypted() {
      try {
        const file = encryptedFile(oldRoot);
        return file.exists ? await file.text() : null;
      } catch {
        return null;
      }
    },
    async readNewEncrypted() {
      try {
        const file = encryptedFile(newRoot);
        return file.exists ? await file.text() : null;
      } catch {
        return null;
      }
    },
    async writeNewEncrypted(content) {
      await writeTextAtomically(newRoot, OUTBOX_ENC_FILE, content);
    },
    async listOldAttachmentFiles() {
      try {
        if (!oldFilesDir.exists) return [];
        return oldFilesDir
          .list()
          .filter((item): item is File => item instanceof File)
          .map((item) => item.name);
      } catch {
        return [];
      }
    },
    async hasNewAttachmentFile(name) {
      return new File(newFilesDir, name).exists;
    },
    async copyOldAttachmentToNew(name) {
      if (!newFilesDir.exists) newFilesDir.create({ intermediates: true, idempotent: true });
      const src = new File(oldFilesDir, name);
      if (!src.exists) return;
      const tmp = new File(newFilesDir, `.tmp-${name}`);
      if (tmp.exists) tmp.delete();
      try {
        await src.copy(tmp, { overwrite: true });
        await tmp.move(new File(newFilesDir, name), { overwrite: true });
      } catch (error) {
        try {
          if (tmp.exists) tmp.delete();
        } catch {
          undefined;
        }
        throw error;
      }
    },
    async deleteOldEncrypted() {
      const file = encryptedFile(oldRoot);
      if (file.exists) file.delete();
    },
    async deleteOldAttachmentFile(name) {
      const file = new File(oldFilesDir, name);
      if (file.exists) file.delete();
    },
    async deleteOldRootIfEmpty() {
      try {
        if (oldFilesDir.exists && oldFilesDir.list().length === 0) oldFilesDir.delete();
        if (oldRoot.exists && oldRoot.list().length === 0) oldRoot.delete();
      } catch {
        return;
      }
    },
    async readKey(name) {
      const value = await readJson<unknown>(name);
      return typeof value === "string" ? value : null;
    },
    async writeKey(name, value) {
      await writeJson(name, value);
    },
  });
  if (result.status !== "aborted-keychain-error") migrationCompleted = true;
}

const noopBackend: OutboxStorageBackend = {
  readEncrypted: async () => null,
  writeEncrypted: async () => undefined,
  deleteEncrypted: async () => undefined,
  readLegacy: async () => null,
  deleteLegacy: async () => undefined,
  readKey: async () => null,
  writeKey: async () => undefined,
  removeKey: async () => undefined,
};

let canRemoveKeyGuard: () => boolean = () => true;

export function setOutboxKeyGuard(guard: () => boolean): void {
  canRemoveKeyGuard = guard;
}

const nativeBackend: OutboxStorageBackend = SUPPORTED
  ? {
      migrateBeforeRead: migrateCacheToPersistentIfNeeded,
      canRemoveKeyOnEmpty: () => canRemoveKeyGuard(),
      async readEncrypted() {
        try {
          const file = encryptedFile(outboxRootDir());
          return file.exists ? await file.text() : null;
        } catch {
          return null;
        }
      },
      async writeEncrypted(content) {
        if (Platform.OS === "ios" && !iosExclusionChecked) await ensureIosBackupExcluded();
        await writeTextAtomically(outboxRootDir(), OUTBOX_ENC_FILE, content);
      },
      async deleteEncrypted() {
        try {
          const file = encryptedFile(outboxRootDir());
          if (file.exists) file.delete();
        } catch {
          return;
        }
      },
      async readLegacy() {
        try {
          const file = legacyFile();
          return file.exists ? await file.text() : null;
        } catch {
          return null;
        }
      },
      async deleteLegacy() {
        try {
          const file = legacyFile();
          if (file.exists) file.delete();
        } catch {
          return;
        }
      },
      async readKey(name) {
        const value = await readJson<unknown>(name);
        return typeof value === "string" ? value : null;
      },
      async writeKey(name, value) {
        await writeJson(name, value);
      },
      async removeKey(name) {
        await removeKey(name);
      },
    }
  : noopBackend;

const store = createOutboxStore(nativeBackend);

export function readOutbox(): Promise<unknown> {
  return store.read();
}

export function writeOutbox(entries: OutboxEntry[]): Promise<void> {
  return store.write(entries);
}

export function ensureOutboxKey(): Promise<string | null> {
  return store.ensureKey();
}

export function readOutboxKey(): Promise<string | null> {
  return store.readKey();
}

export function flushOutboxStore(): Promise<void> {
  return store.flush();
}
