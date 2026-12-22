import type { KeyVault, LegacyIdentity, VaultRecord } from "./webIdentity.ts";

const DB_NAME = "fuyu-keys";
const STORE = "keys";
const IDENTITY = "identity.v1";

function request<T>(work: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    work.onsuccess = () => resolve(work.result);
    work.onerror = () => reject(work.error);
  });
}

function open(): Promise<IDBDatabase> {
  const factory = globalThis.indexedDB;
  if (!factory) return Promise.reject(new Error("IndexedDB is not available"));
  const opening = factory.open(DB_NAME, 1);
  opening.onupgradeneeded = () => {
    if (!opening.result.objectStoreNames.contains(STORE)) opening.result.createObjectStore(STORE);
  };
  return request(opening);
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
    async get() {
      const value = await withStore<unknown>("readonly", (store) => store.get(IDENTITY));
      return value && typeof value === "object" ? (value as VaultRecord) : null;
    },
    async put(record) {
      await withStore("readwrite", (store) => store.put(record, IDENTITY));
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
