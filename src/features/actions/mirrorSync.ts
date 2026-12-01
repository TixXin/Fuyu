import { reconcileMirror, type ActionDoc, type MirrorItem, type MirrorLocal } from "./mirror.ts";

export type HostActions = { docs: ActionDoc[]; unknown: ReadonlySet<string> };

export type MirrorSyncDeps = {
  list: () => Promise<HostActions>;
  save: (doc: ActionDoc) => Promise<unknown>;
  remove: (id: string) => Promise<unknown>;
  loadMirror: () => MirrorItem[];
  saveMirror: (items: readonly MirrorItem[]) => void;
  loadLocal: () => MirrorLocal;
  saveLocal: (local: MirrorLocal) => void;
};

export function createMirrorSync(deps: MirrorSyncDeps) {
  let running: Promise<void> | null = null;
  let again = false;

  const once = async () => {
    let host: HostActions;
    try {
      host = await deps.list();
    } catch {
      return;
    }
    const local = deps.loadLocal();
    const plan = reconcileMirror(host.docs, deps.loadMirror(), local, host.unknown);
    const seen = { ...plan.seen };
    const keepOld = (id: string) => {
      if (Object.prototype.hasOwnProperty.call(local.seen, id)) seen[id] = local.seen[id];
      else delete seen[id];
    };
    for (const doc of plan.save) await deps.save(doc).catch(() => keepOld(doc.id));
    for (const id of plan.remove) await deps.remove(id).catch(() => keepOld(id));
    if (plan.mirrorChanged) deps.saveMirror(plan.mirror);
    if (plan.seenChanged || plan.save.length > 0 || plan.remove.length > 0) deps.saveLocal({ seen });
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
