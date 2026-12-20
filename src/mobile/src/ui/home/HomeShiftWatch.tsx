import { ShiftWatch } from "../approvals/ShiftWatch.tsx";
import { homeSnapshot } from "./homeSnapshot.ts";

type Group<T> = { id: string; data: readonly T[] };

export function HomeShiftWatch<T extends { key: string }>({ groups, asking, extra = "" }: { groups: readonly Group<T>[]; asking: (row: T, group: string) => string | null | undefined; extra?: string }) {
  const snapshot = homeSnapshot(groups, asking, extra);
  return <ShiftWatch keys={snapshot.keys} extra={snapshot.extra} />;
}
