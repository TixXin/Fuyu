import { protectedSnapshot, type ShiftSnapshot } from "../approvals/orderShift.ts";

type Group<T> = { id: string; data: readonly T[] };

export function homeSnapshot<T extends { key: string }>(groups: readonly Group<T>[], asking: (row: T, group: string) => string | null | undefined, extra: string): ShiftSnapshot {
  const keys: string[] = [];
  const marked = new Set<string>();
  const asks: string[] = [];
  for (const group of groups) {
    keys.push(`group:${group.id}`);
    for (const row of group.data) {
      const key = `${group.id}:${row.key}`;
      keys.push(key);
      const ask = asking(row, group.id);
      if (ask) {
        marked.add(key);
        asks.push(`${key}=${ask}`);
      }
    }
  }
  const snapshot = protectedSnapshot(keys, marked, `${extra}|${asks.join(",")}`);
  return snapshot;
}
