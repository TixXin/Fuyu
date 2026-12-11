export const IDLE_CLOSE_MS = 5 * 60_000;

export class McpPool {
  constructor({ open, idleMs = IDLE_CLOSE_MS }) {
    this.open = open;
    this.idleMs = idleMs;
    this.entries = new Map();
  }

  async use(serverId, pluginId, work) {
    const entry = this.entry(serverId, pluginId);
    entry.busy += 1;
    clearTimeout(entry.timer);
    try {
      const session = await entry.ready;
      return await work(session);
    } finally {
      entry.busy -= 1;
      this.idle(serverId, entry);
    }
  }

  entry(serverId, pluginId) {
    const current = this.entries.get(serverId);
    if (current && !current.session?.closed) return current;
    const entry = { busy: 0, timer: null, session: null, ready: null };
    entry.ready = Promise.resolve()
      .then(() => this.open(serverId, pluginId))
      .then((session) => {
        entry.session = session;
        session.onClosed = () => {
          if (this.entries.get(serverId) === entry) this.entries.delete(serverId);
        };
        return session;
      });
    entry.ready.catch(() => {
      if (this.entries.get(serverId) === entry) this.entries.delete(serverId);
    });
    this.entries.set(serverId, entry);
    return entry;
  }

  idle(serverId, entry) {
    if (entry.busy > 0 || this.entries.get(serverId) !== entry) return;
    clearTimeout(entry.timer);
    entry.timer = setTimeout(() => {
      if (entry.busy > 0 || this.entries.get(serverId) !== entry) return;
      this.entries.delete(serverId);
      void entry.session?.close().catch(() => undefined);
    }, this.idleMs);
    entry.timer.unref?.();
  }

  async closeAll() {
    const entries = [...this.entries.values()];
    this.entries.clear();
    await Promise.all(
      entries.map(async (entry) => {
        clearTimeout(entry.timer);
        const session = await entry.ready.catch(() => null);
        await session?.close().catch(() => undefined);
      }),
    );
  }

  size() {
    return this.entries.size;
  }
}
