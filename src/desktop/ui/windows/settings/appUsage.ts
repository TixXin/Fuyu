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

export type CoreUsage = { memoryBytes: number; cpuPercent: number | null; mainBytes: number; engineBytes: number; mainCpu: number | null; engineCpu: number | null };

export type MemoryTrend = "steady" | "rising" | "falling" | "wavy";

export type MemoryLevel = "normal" | "high" | "veryHigh";

const MB = 1024 * 1024;
const TREND_MIN_BYTES = 8 * MB;
const TREND_MIN_RATIO = 0.05;
const NORMAL_BYTES_MAC = 250 * MB;
const NORMAL_BYTES_OTHER = 200 * MB;
export const GAUGE_LEVELS = 3;

export function coreUsage(summary: UsageSummary | null): CoreUsage | null {
  if (!summary) return null;
  const main = summary.groups.find((group) => group.kind === "main");
  const engine = summary.groups.find((group) => group.kind === "other");
  if (!main?.count && !engine?.count) return null;
  const mainBytes = main?.memoryBytes ?? 0;
  const engineBytes = engine?.memoryBytes ?? 0;
  const mainCpu = main?.cpuPercent ?? null;
  const engineCpu = engine?.cpuPercent ?? null;
  return {
    memoryBytes: mainBytes + engineBytes,
    cpuPercent: mainCpu === null && engineCpu === null ? null : (mainCpu ?? 0) + (engineCpu ?? 0),
    mainBytes,
    engineBytes,
    mainCpu,
    engineCpu,
  };
}

export function pushHistory(history: readonly number[], value: number, limit: number): number[] {
  const next = [...history, value];
  return next.length > limit ? next.slice(next.length - limit) : next;
}

export function memoryTrend(history: readonly number[]): MemoryTrend {
  if (history.length < 6) return "steady";
  const third = Math.floor(history.length / 3);
  const average = (values: readonly number[]) => sum(values) / values.length;
  const first = average(history.slice(0, third));
  const middle = average(history.slice(third, history.length - third));
  const last = average(history.slice(history.length - third));
  const tolerance = Math.max(TREND_MIN_BYTES, first * TREND_MIN_RATIO);
  if (last - first > tolerance && middle - first > -tolerance / 2 && last - middle > -tolerance / 2) return "rising";
  if (first - last > tolerance) return "falling";
  return Math.max(...history) - Math.min(...history) > tolerance * 2 ? "wavy" : "steady";
}

export function normalFootprintBytes(mac: boolean): number {
  return mac ? NORMAL_BYTES_MAC : NORMAL_BYTES_OTHER;
}

export function memoryLevel(bytes: number, normalBytes: number): MemoryLevel {
  if (bytes <= normalBytes) return "normal";
  return bytes <= normalBytes * 2 ? "high" : "veryHigh";
}

export function gaugeFill(bytes: number, normalBytes: number): number {
  if (bytes <= 0 || normalBytes <= 0) return 0;
  return Math.min(bytes / (normalBytes * GAUGE_LEVELS), 1);
}
