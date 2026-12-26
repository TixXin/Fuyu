import { isBackupKey, type BackupKey } from "./backup.ts";
import { joinDaily } from "./dailyJoin.ts";
import { ROLLBACK_HOLD_KEY, settingsHeld } from "./rollbackHold.ts";
import { mergeChange, mergeFields, mergeLaterChange, sameSetting, settingChange, unsavedChanges, type SettingChange } from "./settingsChanges.ts";
import { currentKeys, fileKeys, fingerprint, settingsToApply, syncedKeys, syncedKeysText, type SettingsKeys } from "./settingsFile.ts";

export const SAVE_DELAY_MS = 300;
export const RETRY_DELAYS_MS = [2_000, 10_000, 60_000] as const;
const MAX_REMEMBERED_LENGTH = 64 * 1024;

type Timer = ReturnType<typeof setTimeout>;

export type SettingsClientOptions = {
  read: (key: string) => string | null;
  write: (keys: SettingsKeys, removed: BackupKey[]) => void;
  readFile: () => Promise<string | null>;
  save: (changes: SettingChange[], complete: boolean) => Promise<SettingsKeys | null>;
  keepOriginal: () => Promise<void>;
  readSynced: () => string | null;
  readSyncedKeys: () => string | null;
  saveSynced: (print: string, keys: string) => void;
  caughtUp?: () => Promise<void>;
  setTimer?: (callback: () => void, ms: number) => Timer;
  clearTimer?: (id: Timer) => void;
};

export type AppliedSettings = { keys: Record<string, unknown>; previous?: Record<string, unknown>; removed?: readonly string[] };

export function createSettingsClient(options: SettingsClientOptions) {
  const setTimer = options.setTimer ?? ((callback, ms) => globalThis.setTimeout(callback, ms));
  const clearTimer = options.clearTimer ?? ((id) => globalThis.clearTimeout(id));
  const seen = new Map<BackupKey, string | null>();
  let pending = new Map<BackupKey, SettingChange>();
  let sending: ReadonlySet<BackupKey> = new Set();
  let applying: ReadonlyMap<BackupKey, string | null> = new Map();
  let originalKept = false;
  let reconcileNeeded = false;
  let fileWins = false;
  let confirmNeeded = false;
  let failures = 0;
  let timer: Timer | null = null;
  let running: Promise<void> | null = null;

  const held = () => {
    if (!settingsHeld(options.read)) return false;
    reconcileNeeded = true;
    fileWins = true;
    return true;
  };

  const remember = (key: BackupKey, value: string | null) => {
    if (value !== null && value.length > MAX_REMEMBERED_LENGTH) seen.delete(key);
    else seen.set(key, value);
  };

  for (const [key, value] of Object.entries(currentKeys(options.read))) remember(key as BackupKey, value);

  const apply = (keys: Map<BackupKey, string | null>) => {
    if (keys.size === 0) return;
    applying = keys;
    const written: SettingsKeys = {};
    const removed: BackupKey[] = [];
    for (const [key, value] of keys) {
      if (value === null) removed.push(key);
      else written[key] = value;
    }
    try {
      options.write(written, removed);
    } finally {
      applying = new Map();
    }
  };

  const meet = (key: BackupKey, inFile: string | null) => {
    if (key !== "fuyu-daily-widgets") return null;
    const both = joinDaily(options.read(key), inFile);
    if (both === null) return null;
    pending.delete(key);
    if (!sameSetting(key, both, inFile)) pending.set(key, settingChange(key, inFile, both));
    return both;
  };

  const schedule = (ms: number) => {
    if (timer !== null) clearTimer(timer);
    timer = setTimer(() => {
      timer = null;
      void run();
    }, ms);
  };

  const settle = (file: SettingsKeys, sent: readonly SettingChange[]) => {
    if (held()) return;
    const updates = new Map<BackupKey, string | null>();
    for (const change of sent) {
      const { key, after } = change;
      if (pending.has(key)) continue;
      const committed = file[key] ?? null;
      const local = options.read(key);
      if (sameSetting(key, local, committed)) continue;
      if (local === after) updates.set(key, committed);
      else if (local !== null) {
        const merged = mergeLaterChange(committed, change, local);
        if (merged !== null && !sameSetting(key, merged, local)) updates.set(key, merged);
      }
    }
    apply(updates);
    if (pending.size === 0 && unsavedChanges(currentKeys(options.read), file).length === 0) options.saveSynced(fingerprint(file), syncedKeysText(file));
  };

  const submit = async (changes: SettingChange[], complete: boolean) => {
    const saved = await options.save(changes, complete);
    if (saved) {
      settle(saved, changes);
      return;
    }
    if (held()) return;
    if (complete) throw new Error("The settings file changed while it was being created.");
    const everything = unsavedChanges(currentKeys(options.read), {});
    const created = await options.save(everything, true);
    if (!created) throw new Error("The settings file could not be created.");
    settle(created, everything);
  };

  const catchUp = async () => {
    const file = fileKeys(await options.readFile());
    if (held()) return;
    if (!file) {
      pending = new Map();
      await submit(unsavedChanges(currentKeys(options.read), {}), true);
      return;
    }
    const synced = options.readSynced();
    const newer = fileWins ? file : settingsToApply(file, synced);
    if (newer) {
      const inFileBefore = syncedKeys(options.readSyncedKeys(), synced);
      const updates = new Map<BackupKey, string | null>();
      for (const [name, value] of Object.entries(newer)) {
        const key = name as BackupKey;
        const joined = fileWins || inFileBefore.has(key) ? null : meet(key, value);
        const own = pending.get(key);
        const next = joined ?? (own ? mergeChange(value, own) : value);
        if (options.read(key) !== next) updates.set(key, next);
      }
      for (const { key, before } of unsavedChanges(currentKeys(options.read), file)) {
        if (before === null && inFileBefore.has(key) && !pending.has(key)) updates.set(key, null);
      }
      apply(updates);
    }
    const unsaved = unsavedChanges(currentKeys(options.read), file).filter(
      ({ key, before }) => !pending.has(key) && (!newer || before === null),
    ).map((change) => (change.before === null ? { ...change, found: true } : change));
    if (unsaved.length > 0) await submit(unsaved, false);
    else settle(file, []);
  };

  const attempt = async () => {
    if (held()) return;
    if (!originalKept) {
      await options.keepOriginal();
      originalKept = true;
    }
    if (reconcileNeeded) {
      reconcileNeeded = false;
      try {
        await catchUp();
      } catch (error) {
        reconcileNeeded = true;
        throw error;
      }
      if (held()) return;
      fileWins = false;
      confirmNeeded = true;
    }
    while (pending.size > 0 && !held()) {
      const batch = [...pending.values()];
      pending = new Map();
      sending = new Set(batch.map(({ key }) => key));
      try {
        await submit(batch, false);
      } catch (error) {
        for (const change of batch) {
          const newer = pending.get(change.key);
          pending.set(change.key, newer ? settingChange(change.key, change.before, newer.after, change) : change);
        }
        throw error;
      } finally {
        sending = new Set();
      }
    }
    failures = 0;
    if (!confirmNeeded || held()) return;
    confirmNeeded = false;
    options.caughtUp?.().catch((error: unknown) => console.error("Failed to confirm the settings put back at startup", error));
  };

  function run(): Promise<void> {
    running ??= attempt()
      .catch((error: unknown) => {
        if (failures < RETRY_DELAYS_MS.length) console.error("Failed to save the settings", error);
        schedule(RETRY_DELAYS_MS[Math.min(failures, RETRY_DELAYS_MS.length - 1)]);
        failures += 1;
      })
      .finally(() => {
        running = null;
      });
    return running;
  }

  return {
    start() {
      reconcileNeeded = true;
      return run();
    },
    onOwnWrite(key: string, replaced: string | null, after: string | null) {
      if (!isBackupKey(key)) return;
      const before = seen.has(key) ? (seen.get(key) ?? null) : replaced;
      remember(key, after);
      if (applying.has(key) && applying.get(key) === after) return;
      if (before === after && replaced === after && !pending.has(key)) return;
      if (held()) return;
      const earlier = pending.get(key);
      pending.set(key, settingChange(key, earlier ? earlier.before : before, after, earlier));
      schedule(SAVE_DELAY_MS);
    },
    onStorage(event: { key: string | null; newValue: string | null }) {
      if (event.key !== null && isBackupKey(event.key)) remember(event.key, event.newValue);
      if (event.key === ROLLBACK_HOLD_KEY && event.newValue === null && reconcileNeeded) schedule(SAVE_DELAY_MS);
    },
    async onApplied(applied: AppliedSettings) {
      if (held()) return;
      const updates = new Map<BackupKey, string | null>();
      for (const [key, value] of Object.entries(applied.keys)) {
        if (!isBackupKey(key) || typeof value !== "string") continue;
        const previous = applied.previous?.[key];
        const joined = typeof previous === "string" ? null : meet(key, value);
        if (joined !== null) {
          updates.set(key, joined);
          schedule(SAVE_DELAY_MS);
          continue;
        }
        const merged = mergeFields(options.read(key), typeof previous === "string" ? previous : null, value);
        if (merged !== null || (!pending.has(key) && !sending.has(key))) updates.set(key, merged ?? value);
      }
      for (const key of applied.removed ?? []) {
        if (isBackupKey(key) && !pending.has(key) && !sending.has(key) && options.read(key) !== null) updates.set(key, null);
      }
      apply(updates);
      await running;
      const file = fileKeys(await options.readFile());
      if (file) settle(file, []);
    },
    flush() {
      if (timer === null || pending.size === 0) return;
      clearTimer(timer);
      timer = null;
      void run();
    },
  };
}
