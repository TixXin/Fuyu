import { HANDLED_KEY, loadHandled, sameHandled, saveHandled, withHandled } from "./storage.ts";

export interface HandledStore {
  get(): readonly string[];
  mark(keys: readonly string[], present: ReadonlySet<string>): void;
  subscribe(listener: () => void): () => void;
  follow(event: Pick<StorageEvent, "key" | "newValue">): void;
}

export function createHandledStore(): HandledStore {
  let value: readonly string[] | null = null;
  let mine: readonly string[] = [];
  const listeners = new Set<() => void>();
  const follow: HandledStore["follow"] = (event) => {
    if (event.key !== HANDLED_KEY && event.key !== null) return;
    if (event.newValue === null) mine = [];
    const stored = loadHandled();
    const merged = withHandled(stored, mine);
    if (!sameHandled(merged, stored)) saveHandled(merged);
    set(merged);
  };
  const set = (next: readonly string[]) => {
    if (value && sameHandled(next, value)) return;
    value = next;
    listeners.forEach((listener) => listener());
  };
  return {
    get: () => (value ??= loadHandled()),
    mark(keys, present) {
      mine = withHandled(mine, keys, present);
      const next = withHandled(loadHandled(), mine, present);
      saveHandled(next);
      set(next);
    },
    subscribe(listener) {
      if (listeners.size === 0) {
        window.addEventListener("storage", follow);
        value = null;
      }
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
        if (listeners.size === 0) window.removeEventListener("storage", follow);
      };
    },
    follow,
  };
}

export const handledStore = createHandledStore();
