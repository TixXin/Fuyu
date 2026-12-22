export type KeychainOptions = { keychainAccessible?: number; accessGroup?: string };
export type KeychainGroups = { shared: string; own: string };
export type KeychainApi = {
  getItem(key: string, options?: KeychainOptions): string | null;
  getItemAsync(key: string, options?: KeychainOptions): Promise<string | null>;
  setItemAsync(key: string, value: string, options?: KeychainOptions): Promise<void>;
  deleteItemAsync(key: string, options?: KeychainOptions): Promise<void>;
};

export const FORMERLY_SHARED_KEYS: readonly string[] = ["fuyu.identity.v1", "fuyu.device.v1", "fuyu.paired.v2"];

async function quiet<T>(work: () => Promise<T>): Promise<T | null> {
  try {
    return await work();
  } catch {
    return null;
  }
}

export function keychainStore(api: KeychainApi, accessible: number, groups: KeychainGroups | null) {
  const options: KeychainOptions = { keychainAccessible: accessible };
  const lines = new Map<string, Promise<unknown>>();
  const leaving = (key: string) =>
    groups && FORMERLY_SHARED_KEYS.includes(key)
      ? { own: { ...options, accessGroup: groups.own }, shared: { ...options, accessGroup: groups.shared } }
      : null;

  function inLine<T>(key: string, work: () => Promise<T>): Promise<T> {
    const next = (lines.get(key) ?? Promise.resolve()).then(work, work);
    lines.set(key, next.catch(() => undefined));
    return next;
  }

  async function dropShared(key: string, value: string, shared: KeychainOptions) {
    try {
      await api.deleteItemAsync(key, { accessGroup: shared.accessGroup });
    } catch {
      await quiet(() => api.setItemAsync(key, value, shared));
    }
  }

  async function bringHome(key: string, value: string, own: KeychainOptions, shared: KeychainOptions) {
    await quiet(async () => {
      await api.setItemAsync(key, value, own);
      if ((await api.getItemAsync(key, own)) !== value) return;
      await api.deleteItemAsync(key, { accessGroup: shared.accessGroup });
    });
  }

  return {
    async read(key: string): Promise<string | null> {
      const moving = leaving(key);
      if (!moving) return api.getItemAsync(key);
      return inLine(key, async () => {
        const shared = await quiet(() => api.getItemAsync(key, moving.shared));
        if (shared === null) return api.getItemAsync(key);
        await bringHome(key, shared, moving.own, moving.shared);
        return shared;
      });
    },
    readNow(key: string): string | null {
      const moving = leaving(key);
      if (moving) {
        try {
          const shared = api.getItem(key, moving.shared);
          if (shared !== null) return shared;
        } catch {
          return api.getItem(key);
        }
      }
      return api.getItem(key);
    },
    async write(key: string, value: string): Promise<void> {
      const moving = leaving(key);
      if (!moving) return api.setItemAsync(key, value, options);
      return inLine(key, async () => {
        await api.setItemAsync(key, value, moving.own);
        await dropShared(key, value, moving.shared);
      });
    },
    async remove(key: string): Promise<void> {
      const moving = leaving(key);
      if (!moving) return api.deleteItemAsync(key);
      return inLine(key, async () => {
        await quiet(() => api.deleteItemAsync(key, { accessGroup: moving.shared.accessGroup }));
        await quiet(() => api.deleteItemAsync(key, { accessGroup: moving.own.accessGroup }));
        await quiet(() => api.deleteItemAsync(key));
      });
    },
  };
}
