export type KeychainOptions = { keychainAccessible?: number; accessGroup?: string };
export type KeychainGroups = { shared: string; own: string };
export type KeychainApi = {
  getItem(key: string, options?: KeychainOptions): string | null;
  getItemAsync(key: string, options?: KeychainOptions): Promise<string | null>;
  setItemAsync(key: string, value: string, options?: KeychainOptions): Promise<void>;
  deleteItemAsync(key: string, options?: KeychainOptions): Promise<void>;
};

export const SHARED_KEYS: readonly string[] = ["fuyu.identity.v1", "fuyu.device.v1", "fuyu.paired.v2"];

async function quiet<T>(work: () => Promise<T>): Promise<T | null> {
  try {
    return await work();
  } catch {
    return null;
  }
}

export function keychainStore(api: KeychainApi, accessible: number, groups: KeychainGroups | null) {
  const own: KeychainOptions = { keychainAccessible: accessible };
  const shares = (key: string) => (groups && SHARED_KEYS.includes(key) ? { groups, options: { ...own, accessGroup: groups.shared } } : null);

  async function move(key: string, value: string, options: KeychainOptions, from: string) {
    await quiet(async () => {
      await api.setItemAsync(key, value, options);
      if ((await api.getItemAsync(key, options)) !== value) return;
      await api.deleteItemAsync(key, { accessGroup: from });
    });
  }

  return {
    async read(key: string): Promise<string | null> {
      const shared = shares(key);
      if (!shared) return api.getItemAsync(key);
      const current = await quiet(() => api.getItemAsync(key, shared.options));
      if (current !== null) return current;
      const old = await api.getItemAsync(key);
      if (old !== null) await move(key, old, shared.options, shared.groups.own);
      return old;
    },
    readNow(key: string): string | null {
      const shared = shares(key);
      if (shared) {
        try {
          const current = api.getItem(key, shared.options);
          if (current !== null) return current;
        } catch {
          return api.getItem(key);
        }
      }
      return api.getItem(key);
    },
    async write(key: string, value: string): Promise<void> {
      const shared = shares(key);
      if (!shared) return api.setItemAsync(key, value, own);
      try {
        await api.setItemAsync(key, value, shared.options);
      } catch {
        await api.setItemAsync(key, value, own);
        await quiet(() => api.deleteItemAsync(key, { accessGroup: shared.groups.shared }));
        return;
      }
      await quiet(() => api.deleteItemAsync(key, { accessGroup: shared.groups.own }));
    },
    async remove(key: string): Promise<void> {
      const shared = shares(key);
      if (!shared) return api.deleteItemAsync(key);
      await quiet(() => api.deleteItemAsync(key, { accessGroup: shared.groups.shared }));
      await quiet(() => api.deleteItemAsync(key, { accessGroup: shared.groups.own }));
      await quiet(() => api.deleteItemAsync(key));
    },
  };
}
