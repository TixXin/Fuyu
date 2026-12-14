export type PendingItem = { id: number; agent?: string; toolName?: string; sessionId?: string };

function readItems(answer: unknown): PendingItem[] {
  const list = (answer as { approvals?: unknown } | null)?.approvals;
  if (!Array.isArray(list)) return [];
  return list.filter((item): item is PendingItem => typeof (item as PendingItem | null)?.id === "number");
}

export function createPendingWatch(request: (desktopId: string) => Promise<unknown>) {
  const known = new Map<string, PendingItem[]>();
  const tickets = new Map<string, number>();
  return {
    async refresh(desktopId: string): Promise<{ added: PendingItem[]; all: PendingItem[] } | null> {
      const ticket = (tickets.get(desktopId) ?? 0) + 1;
      tickets.set(desktopId, ticket);
      try {
        const all = readItems(await request(desktopId));
        if (tickets.get(desktopId) !== ticket) return null;
        const before = known.get(desktopId);
        known.set(desktopId, all);
        const seen = new Set((before ?? []).map((item) => item.id));
        return { added: before ? all.filter((item) => !seen.has(item.id)) : [], all };
      } catch {
        return null;
      }
    },
    async list(desktopId: string): Promise<PendingItem[] | null> {
      try {
        return readItems(await request(desktopId));
      } catch {
        return null;
      }
    },
    idsFor(desktopIds: Iterable<string>): Record<string, number[]> {
      const out: Record<string, number[]> = {};
      for (const id of desktopIds) {
        const items = known.get(id);
        if (items) out[id] = items.map((item) => item.id);
      }
      return out;
    },
    drop(desktopId: string) {
      known.delete(desktopId);
      tickets.delete(desktopId);
    },
  };
}
