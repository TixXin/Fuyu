export type FollowedStore<T> = {
  current: () => T;
  commit: (next: T) => void;
  subscribe: (listener: () => void) => () => void;
};

export function createFollowedStore<T>(key: string, read: () => T, write: (next: T) => void): FollowedStore<T> {
  let cached: { value: T } | null = null;
  let following = false;
  const listeners = new Set<() => void>();
  const notify = () => {
    for (const listener of listeners) listener();
  };
  const follow = () => {
    if (following) return;
    following = true;
    window.addEventListener("storage", (event) => {
      if (event.key !== key && event.key !== null) return;
      cached = null;
      notify();
    });
  };
  return {
    current: () => {
      follow();
      cached ??= { value: read() };
      return cached.value;
    },
    commit: (next) => {
      follow();
      cached = { value: next };
      write(next);
      notify();
    },
    subscribe: (listener) => {
      follow();
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}
