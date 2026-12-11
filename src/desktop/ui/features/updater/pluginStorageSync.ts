import { reconcileStorage, type StorageItem, type StorageLocal } from "../../lib/plugin-storage/mirror.ts";

export type StorageSyncDeps = {
  list: () => Promise<readonly StorageItem[]>;
  replace: (item: StorageItem) => Promise<unknown>;
  loadMirror: () => StorageItem[];
  saveMirror: (items: readonly StorageItem[]) => void;
  loadLocal: () => StorageLocal;
  saveLocal: (local: StorageLocal) => void;
};

export function createStorageSync(deps: StorageSyncDeps) {
  let running: Promise<void> | null = null;
  let again = false;

  const once = async () => {
    let host: readonly StorageItem[];
    try {
      host = await deps.list();
    } catch {
      return;
    }
    const local = deps.loadLocal();
    const plan = reconcileStorage(host, deps.loadMirror(), local);
    const seen = { ...plan.seen };
    for (const item of plan.replace) {
      await deps.replace(item).catch(() => {
        if (Object.prototype.hasOwnProperty.call(local.seen, item.id)) seen[item.id] = local.seen[item.id];
        else delete seen[item.id];
      });
    }
    if (plan.mirrorChanged) deps.saveMirror(plan.mirror);
    if (plan.seenChanged || plan.replace.length > 0) deps.saveLocal({ seen });
  };

  const run = (): Promise<void> => {
    if (running) {
      again = true;
      return running;
    }
    running = once().finally(() => {
      running = null;
      if (again) {
        again = false;
        void run();
      }
    });
    return running;
  };

  return { run };
}
