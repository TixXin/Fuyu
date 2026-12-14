import { readJson, writeJson } from "../core/storage.ts";

export const PUSH_PREFS_KEY = "fuyu.push.v1";
export const PUSH_KIND_NAMES = ["approval", "done", "error"] as const;
export type PushKindName = (typeof PUSH_KIND_NAMES)[number];
export type KindSwitches = Record<PushKindName, boolean>;
export type PushPrefs = { enabled: boolean; keepAlive: boolean; promptDismissed: boolean; sawApproval: boolean; kinds: Record<string, KindSwitches>; pendingUnregister: string[] };

export const DEFAULT_PREFS: PushPrefs = { enabled: false, keepAlive: false, promptDismissed: false, sawApproval: false, kinds: {}, pendingUnregister: [] };

export function allKinds(): KindSwitches {
  return { approval: true, done: true, error: true };
}

export function readPrefs(value: unknown): PushPrefs {
  const record = (value && typeof value === "object" ? value : {}) as Partial<Record<keyof PushPrefs, unknown>>;
  const kinds: Record<string, KindSwitches> = {};
  if (record.kinds && typeof record.kinds === "object") {
    for (const [id, raw] of Object.entries(record.kinds as Record<string, unknown>)) {
      const item = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<PushKindName, unknown>>;
      kinds[id] = { approval: item.approval !== false, done: item.done !== false, error: item.error !== false };
    }
  }
  return { enabled: record.enabled === true, keepAlive: record.keepAlive === true, promptDismissed: record.promptDismissed === true, sawApproval: record.sawApproval === true, kinds, pendingUnregister: Array.isArray(record.pendingUnregister) ? record.pendingUnregister.filter((id): id is string => typeof id === "string") : [] };
}

export function switchesOf(prefs: PushPrefs, desktopId: string): KindSwitches {
  return prefs.kinds[desktopId] ?? allKinds();
}

export function kindsOf(prefs: PushPrefs, desktopId: string): PushKindName[] {
  const switches = switchesOf(prefs, desktopId);
  return PUSH_KIND_NAMES.filter((kind) => switches[kind]);
}

export type PrefsIo = { read: () => Promise<unknown>; write: (value: PushPrefs) => Promise<void> };

export const storagePrefsIo: PrefsIo = { read: () => readJson<unknown>(PUSH_PREFS_KEY), write: (value) => writeJson(PUSH_PREFS_KEY, value) };

export function createPrefsStore(io: PrefsIo = storagePrefsIo) {
  let value = DEFAULT_PREFS;
  let loading: Promise<PushPrefs> | null = null;
  let saving: Promise<void> = Promise.resolve();
  const listeners = new Set<() => void>();
  const emit = () => {
    for (const listener of listeners) listener();
  };
  const load = () => {
    loading ??= io.read().then((stored) => {
      value = readPrefs(stored);
      emit();
      return value;
    }, () => value);
    return loading;
  };
  return {
    get: () => value,
    load,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async update(change: Partial<PushPrefs> | ((current: PushPrefs) => Partial<PushPrefs>)): Promise<PushPrefs> {
      await load();
      const patch = typeof change === "function" ? change(value) : change;
      value = { ...value, ...patch };
      const snapshot = value;
      emit();
      saving = saving.then(() => io.write(snapshot)).catch(() => undefined);
      await saving;
      return snapshot;
    },
  };
}

export type PrefsStore = ReturnType<typeof createPrefsStore>;
export const prefsStore = createPrefsStore();
