import { groupOf } from "./sessionGroups.ts";

export type SessionFilter = "all" | "needs" | "running";

type Filterable = { sessionId: string; light: string };

export type SessionFilterCounts = {
  all: number;
  needs: number;
  running: number;
};

export function countSessionFilters(sessions: readonly Filterable[], pending: ReadonlyMap<string, number>): SessionFilterCounts {
  let needs = 0;
  let running = 0;
  for (const item of sessions) {
    const group = groupOf(item.light, pending.get(item.sessionId) ?? 0);
    if (group === "needs") needs += 1;
    else if (group === "running") running += 1;
  }
  return { all: sessions.length, needs, running };
}

export function shouldShowSessionFilters(counts: SessionFilterCounts, active: SessionFilter): boolean {
  if (active !== "all") return true;
  return counts.all >= 3 && (counts.needs > 0 || counts.running > 0);
}

export function applySessionFilter<T extends Filterable>(
  sessions: readonly T[],
  pending: ReadonlyMap<string, number>,
  filter: SessionFilter,
): T[] {
  if (filter === "all") return [...sessions];
  return sessions.filter((item) => groupOf(item.light, pending.get(item.sessionId) ?? 0) === filter);
}
