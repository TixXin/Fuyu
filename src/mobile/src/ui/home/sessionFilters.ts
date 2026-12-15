import { groupOf } from "./sessionGroups.ts";

export type SessionFilter = "all" | "needs" | "running";

type Filterable = { sessionId: string; light: string };

export type SessionFilterCounts = {
  all: number;
  needs: number;
  running: number;
};

type FilterableComputer = {
  sessions: readonly Filterable[];
  pending: ReadonlyMap<string, number>;
};

type FilterableComputerGroup<T> = {
  computer: { id: string };
  live: boolean;
  known: boolean;
  sessions: readonly T[];
};

export function readSessionFilter(value: unknown): SessionFilter {
  return value === "needs" || value === "running" ? value : "all";
}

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

export function countMultiComputerFilters(computers: readonly FilterableComputer[]): SessionFilterCounts {
  let all = 0;
  let needs = 0;
  let running = 0;
  for (const item of computers) {
    const counts = countSessionFilters(item.sessions, item.pending);
    all += counts.all;
    needs += counts.needs;
    running += counts.running;
  }
  return { all, needs, running };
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

export function filterComputerGroups<T, G extends FilterableComputerGroup<T>>(
  groups: readonly G[],
  options: {
    filter: SessionFilter;
    hasQuery: boolean;
    failed?: Readonly<Record<string, string>>;
    timedOut?: Readonly<Record<string, boolean>>;
  },
): G[] {
  if (options.filter === "all" && !options.hasQuery) return [...groups];
  return groups.filter((group) => {
    if (group.sessions.length > 0) return true;
    const id = group.computer.id;
    return group.live && !group.known && !options.failed?.[id] && !options.timedOut?.[id];
  });
}
