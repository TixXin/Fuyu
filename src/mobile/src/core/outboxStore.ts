import { Directory, File, Paths } from "expo-file-system";
import { Platform } from "react-native";
import type { OutboxEntry } from "./outbox.ts";
import {
  createOutboxStore,
  OUTBOX_DIR_NAME,
  OUTBOX_ENC_FILE,
  OUTBOX_LEGACY_FILE,
  type OutboxStorageBackend,
} from "./outboxPersistence.ts";
import { readJson, removeKey, writeJson } from "./storage.ts";

const SUPPORTED = Platform.OS !== "web";

function encryptedDir(): Directory {
  return new Directory(Paths.cache, OUTBOX_DIR_NAME);
}

function encryptedFile(): File {
  return new File(encryptedDir(), OUTBOX_ENC_FILE);
}

function legacyFile(): File {
  return new File(Paths.document, OUTBOX_LEGACY_FILE);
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

const nativeBackend: OutboxStorageBackend = SUPPORTED
  ? {
      async readEncrypted() {
        try {
          const file = encryptedFile();
          return file.exists ? await file.text() : null;
        } catch {
          return null;
        }
      },
      async writeEncrypted(content) {
        const dir = encryptedDir();
        if (!dir.exists) dir.create({ intermediates: true, idempotent: true });
        const file = new File(dir, OUTBOX_ENC_FILE);
        if (!file.exists) file.create({ intermediates: true, overwrite: true });
        await file.write(content);
      },
      async deleteEncrypted() {
        try {
          const file = encryptedFile();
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

export function flushOutboxStore(): Promise<void> {
  return store.flush();
}
