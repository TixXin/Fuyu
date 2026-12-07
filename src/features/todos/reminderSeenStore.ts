import { addDays, isDateString } from "./schedule.ts";
import { loadTodoReminderSeen, saveTodoReminderSeen } from "./storage.ts";

const MAX_KEYS_PER_DAY = 200;

type PersistedSeenRing = {
  version: 1;
  days: Record<string, string[]>;
};

export type ReminderSeenAdapter = {
  has: (key: string) => boolean;
  add: (key: string) => ReminderSeenAdapter;
};

export type ReminderSeenStore = {
  has: (date: string, key: string) => boolean;
  add: (date: string, key: string) => void;
  prune: (logicalDate: string) => void;
  forDate: (date: string) => ReminderSeenAdapter;
  snapshot: () => PersistedSeenRing;
};

function parseRing(raw: unknown): Map<string, Set<string>> {
  const map = new Map<string, Set<string>>();
  if (!raw || typeof raw !== "object") return map;
  const candidate = raw as { version?: unknown; days?: unknown };
  if (candidate.version !== 1 || !candidate.days || typeof candidate.days !== "object") return map;
  for (const [date, list] of Object.entries(candidate.days as Record<string, unknown>)) {
    if (!isDateString(date) || !Array.isArray(list)) continue;
    const keys = new Set<string>();
    for (const item of list) {
      if (typeof item === "string" && item.trim()) {
        keys.add(item);
        if (keys.size >= MAX_KEYS_PER_DAY) break;
      }
    }
    if (keys.size > 0) map.set(date, keys);
  }
  return map;
}

function serializeRing(map: ReadonlyMap<string, ReadonlySet<string>>): PersistedSeenRing {
  const days: Record<string, string[]> = {};
  const dates = [...map.keys()].sort();
  for (const date of dates) {
    const keys = [...(map.get(date) ?? [])].slice(-MAX_KEYS_PER_DAY);
    if (keys.length > 0) days[date] = keys;
  }
  return { version: 1, days };
}

export function createReminderSeenStore(options?: {
  read?: () => unknown;
  write?: (value: PersistedSeenRing) => void;
}): ReminderSeenStore {
  const read = options?.read ?? loadTodoReminderSeen;
  const write = options?.write ?? saveTodoReminderSeen;
  let loaded = false;
  let days = new Map<string, Set<string>>();

  const ensureLoaded = () => {
    if (loaded) return;
    loaded = true;
    try {
      days = parseRing(read());
    } catch {
      days = new Map();
    }
  };

  const persist = () => {
    try {
      write(serializeRing(days));
    } catch {
      return;
    }
  };

  const prune = (logicalDate: string) => {
    if (!isDateString(logicalDate)) return;
    ensureLoaded();
    const oldestAllowed = addDays(logicalDate, -1);
    const newestAllowed = addDays(logicalDate, 1);
    let changed = false;
    for (const date of [...days.keys()]) {
      if (date < oldestAllowed || date > newestAllowed) {
        days.delete(date);
        changed = true;
      }
    }
    if (changed) persist();
  };

  const has = (date: string, key: string): boolean => {
    ensureLoaded();
    return days.get(date)?.has(key) ?? false;
  };

  const add = (date: string, key: string): void => {
    if (!isDateString(date) || !key) return;
    ensureLoaded();
    let bucket = days.get(date);
    if (!bucket) {
      bucket = new Set();
      days.set(date, bucket);
    }
    if (bucket.has(key)) return;
    bucket.add(key);
    if (bucket.size > MAX_KEYS_PER_DAY) {
      const trimmed = [...bucket].slice(-MAX_KEYS_PER_DAY);
      days.set(date, new Set(trimmed));
    }
    persist();
  };

  const forDate = (date: string): ReminderSeenAdapter => {
    const adapter: ReminderSeenAdapter = {
      has: (key) => has(date, key),
      add: (key) => {
        add(date, key);
        return adapter;
      },
    };
    return adapter;
  };

  return {
    has,
    add,
    prune,
    forDate,
    snapshot: () => {
      ensureLoaded();
      return serializeRing(days);
    },
  };
}

export const sharedTodoReminderSeen = createReminderSeenStore();
