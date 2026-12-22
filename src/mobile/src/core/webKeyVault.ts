import { WebKeyError, type KeyVault, type LegacyIdentity } from "./webIdentity.ts";

const DB_NAME = "fuyu-keys";
const STORE = "keys";
const IDENTITY = "identity.v1";
const STORAGE_REFUSED = new Set(["SecurityError", "InvalidStateError"]);

function request<T>(work: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    work.onsuccess = () => resolve(work.result);
    work.onerror = () => reject(work.error);
  });
}

async function open(): Promise<IDBDatabase> {
  try {
    const factory = globalThis.indexedDB;
    if (!factory) throw new WebKeyError("WEB_KEY_NOT_KEPT");
    const opening = factory.open(DB_NAME, 1);
    opening.onupgradeneeded = () => {
      if (!opening.result.objectStoreNames.contains(STORE)) opening.result.createObjectStore(STORE);
    };
    return await request(opening);
  } catch (error) {
    if (STORAGE_REFUSED.has((error as { name?: string } | null)?.name ?? "")) throw new WebKeyError("WEB_KEY_NOT_KEPT", error);
    throw error;
  }
}

async function withStore<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await open();
  try {
    const tx = db.transaction(STORE, mode);
    const done = new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
    const [result] = await Promise.all([request(work(tx.objectStore(STORE))), done]);
    return result;
  } finally {
    db.close();
  }
}

export function indexedDbVault(): KeyVault {
  return {
    get: () => withStore<unknown>("readonly", (store) => store.get(IDENTITY)),
    async add(record) {
      await withStore("readwrite", (store) => store.add(record, IDENTITY));
    },
  };
}

export function localStorageLegacy(key: string): LegacyIdentity {
  const storage = () => globalThis.localStorage;
  return {
    read() {
      try {
        const text = storage()?.getItem(key);
        return text ? JSON.parse(text) : null;
      } catch {
        return null;
      }
    },
    remove() {
      try {
        storage()?.removeItem(key);
      } catch {
        return;
      }
    },
  };
}
