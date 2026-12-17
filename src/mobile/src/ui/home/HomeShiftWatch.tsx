import { protectedSnapshot } from "../approvals/orderShift.ts";
import { ShiftWatch } from "../approvals/ShiftWatch.tsx";

type Group<T> = { id: string; data: readonly T[] };

export function HomeShiftWatch<T extends { key: string }>({ groups, asking, extra = "" }: { groups: readonly Group<T>[]; asking: (row: T, group: string) => boolean; extra?: string }) {
  const keys: string[] = [];
  const marked = new Set<string>();
  for (const group of groups) {
    keys.push(`group:${group.id}`);
    for (const row of group.data) {
      const key = `${group.id}:${row.key}`;
      keys.push(key);
      if (asking(row, group.id)) marked.add(key);
    }
  }
  const snapshot = protectedSnapshot(keys, marked, extra);
  return <ShiftWatch keys={snapshot.keys} extra={snapshot.extra} />;
}
