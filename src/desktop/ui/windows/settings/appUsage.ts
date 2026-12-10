export type ProcessKind = "main" | "webview" | "other";

export type ProcessUsage = { pid: number; kind: ProcessKind; cpuMs: number | null; memoryBytes: number | null };

export type UsageSample = { at: number; processes: readonly ProcessUsage[] };

export type UsageGroup = { kind: ProcessKind; count: number; memoryBytes: number; cpuPercent: number | null };

export type UsageSummary = { count: number; memoryBytes: number; cpuPercent: number | null; groups: UsageGroup[] };

export const USAGE_KINDS: readonly ProcessKind[] = ["main", "webview", "other"];

function sum(values: readonly number[]) {
  return values.reduce((total, value) => total + value, 0);
}

export function summarizeUsage(previous: UsageSample | null, next: UsageSample): UsageSummary {
  const elapsed = previous ? next.at - previous.at : 0;
  const before = new Map<number, number>();
  for (const process of previous?.processes ?? []) {
    if (process.cpuMs !== null) before.set(process.pid, process.cpuMs);
  }
  const cpuOf = (process: ProcessUsage) => {
    const was = before.get(process.pid);
    if (process.cpuMs === null || was === undefined) return 0;
    return (Math.max(0, process.cpuMs - was) / elapsed) * 100;
  };
  const groups = USAGE_KINDS.map((kind): UsageGroup => {
    const members = next.processes.filter((process) => process.kind === kind);
    return {
      kind,
      count: members.length,
      memoryBytes: sum(members.map((process) => process.memoryBytes ?? 0)),
      cpuPercent: elapsed > 0 && members.length > 0 ? sum(members.map(cpuOf)) : null,
    };
  });
  return {
    count: next.processes.length,
    memoryBytes: sum(groups.map((group) => group.memoryBytes)),
    cpuPercent: elapsed > 0 ? sum(groups.map((group) => group.cpuPercent ?? 0)) : null,
    groups,
  };
}

export function formatPercent(value: number | null) {
  if (value === null) return "–";
  return `${value.toFixed(value < 10 ? 1 : 0)}%`;
}
