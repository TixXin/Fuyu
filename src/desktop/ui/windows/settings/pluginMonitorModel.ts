import type { ProcessKind } from "./appUsage.ts";
import type { RowDot } from "./pluginRowStatus.ts";
import type { PluginUsage } from "./usePluginHostStatus.ts";

export type MonitorFilter = "all" | "plugins" | "builtins" | "issues";
export type MonitorSortKey = "default" | "cpu" | "memory" | "apply" | "resources" | "errors" | "name";
export type SortDirection = "desc" | "asc";

const TINY_HEAP_BYTES = 102_400;
const GROWTH_ALERT_BYTES = 1024 * 1024;

export interface MonitorRow {
  id: string;
  name: string;
  builtin: boolean;
  dev?: boolean;
  dot: RowDot;
  label: string;
  usage?: PluginUsage;
}

export interface MonitorSummary {
  total: number;
  running: number;
  plugins: number;
  builtins: number;
  issues: number;
  maxCpuMs: number;
  maxHeapBytes: number;
  totalErrors: number;
}

export function resourceCount(usage?: PluginUsage): number | null {
  if (!usage) return null;
  return usage.services + usage.timers + usage.listeners + usage.clients;
}

export function isIssueRow(row: MonitorRow): boolean {
  return row.dot === "bad" || (row.usage?.errors ?? 0) > 0;
}

export function summarizeMonitorRows(rows: readonly MonitorRow[]): MonitorSummary {
  let running = 0;
  let plugins = 0;
  let builtins = 0;
  let issues = 0;
  let maxCpuMs = 0;
  let maxHeapBytes = 0;
  let totalErrors = 0;
  for (const row of rows) {
    if (row.dot === "ok") running += 1;
    if (row.builtin) builtins += 1;
    else plugins += 1;
    if (isIssueRow(row)) issues += 1;
    if (row.usage) {
      if (row.usage.cpuMs > maxCpuMs) maxCpuMs = row.usage.cpuMs;
      if (typeof row.usage.heapBytes === "number" && row.usage.heapBytes > maxHeapBytes) maxHeapBytes = row.usage.heapBytes;
      totalErrors += row.usage.errors;
    }
  }
  return { total: rows.length, running, plugins, builtins, issues, maxCpuMs, maxHeapBytes, totalErrors };
}

export function monitorRowId(row: Pick<MonitorRow, "id" | "builtin">): string {
  return row.builtin && !row.id.startsWith("@") ? `@fuyu/${row.id}` : row.id;
}

export function filterMonitorRows(rows: readonly MonitorRow[], filter: MonitorFilter, query: string): MonitorRow[] {
  const needle = query.trim().toLowerCase();
  return rows.filter((row) => {
    if (filter === "plugins" && row.builtin) return false;
    if (filter === "builtins" && !row.builtin) return false;
    if (filter === "issues" && !isIssueRow(row)) return false;
    if (!needle) return true;
    return row.name.toLowerCase().includes(needle) || monitorRowId(row).toLowerCase().includes(needle);
  });
}

function compareNullable(a: number | null, b: number | null, direction: SortDirection): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  return direction === "desc" ? b - a : a - b;
}

export function sortMonitorRows(rows: readonly MonitorRow[], sortKey: MonitorSortKey, direction: SortDirection): MonitorRow[] {
  return [...rows].sort((a, b) => {
    if (sortKey === "default") {
      return (b.usage?.errors ?? 0) - (a.usage?.errors ?? 0)
        || (b.usage?.cpuMs ?? 0) - (a.usage?.cpuMs ?? 0)
        || compareNullable(a.usage?.applyMs ?? null, b.usage?.applyMs ?? null, "desc")
        || a.name.localeCompare(b.name);
    }
    if (sortKey === "name") {
      const cmp = a.name.localeCompare(b.name);
      return direction === "asc" ? cmp : -cmp;
    }
    const metric = (row: MonitorRow): number | null => {
      if (sortKey === "cpu") return row.usage ? row.usage.cpuMs : null;
      if (sortKey === "memory") return typeof row.usage?.heapBytes === "number" ? row.usage.heapBytes : null;
      if (sortKey === "apply") return row.usage?.applyMs ?? null;
      if (sortKey === "resources") return resourceCount(row.usage);
      return row.usage ? row.usage.errors : null;
    };
    return compareNullable(metric(a), metric(b), direction)
      || (b.usage?.cpuMs ?? 0) - (a.usage?.cpuMs ?? 0)
      || a.name.localeCompare(b.name);
  });
}

export function cpuShare(cpuMs: number | undefined, maxCpuMs: number): number {
  if (!cpuMs || cpuMs <= 0 || maxCpuMs <= 0) return 0;
  return Math.min(1, cpuMs / maxCpuMs);
}

export function heapShare(heapBytes: number | null | undefined, maxHeapBytes: number): number {
  if (!heapBytes || heapBytes <= 0 || maxHeapBytes <= 0) return 0;
  return Math.min(1, heapBytes / maxHeapBytes);
}

export function formatHeapLabel(bytes: number | null | undefined, tinyLabel: string, formatMb: (value: number) => string): string {
  if (typeof bytes !== "number" || bytes < 0) return "–";
  if (bytes < TINY_HEAP_BYTES) return tinyLabel;
  return formatMb(bytes);
}

export function significantHeapGrowth(deltaBytes: number | null | undefined): number | null {
  if (typeof deltaBytes !== "number" || deltaBytes < GROWTH_ALERT_BYTES) return null;
  return deltaBytes;
}

export function heapRatio(heapUsedBytes: number, rssBytes: number): number {
  if (heapUsedBytes <= 0 || rssBytes <= 0) return 0;
  return Math.min(1, heapUsedBytes / rssBytes);
}

export function hostMemorySegments(heapUsedBytes: number, externalBytes: number | undefined, rssBytes: number): { heapPct: number; externalPct: number } {
  if (rssBytes <= 0) return { heapPct: 0, externalPct: 0 };
  const heapPct = Math.min(100, Math.max(0, (heapUsedBytes / rssBytes) * 100));
  const extRaw = typeof externalBytes === "number" && externalBytes > 0 ? (externalBytes / rssBytes) * 100 : 0;
  const externalPct = Math.min(Math.max(0, 100 - heapPct), extRaw);
  return { heapPct, externalPct };
}

export function memoryShares(groups: readonly { kind: ProcessKind; memoryBytes: number }[], totalBytes: number): { kind: ProcessKind; percent: number }[] {
  if (totalBytes <= 0) return [];
  return groups
    .filter((group) => group.memoryBytes > 0)
    .map((group) => ({ kind: group.kind, percent: Math.min(100, (group.memoryBytes / totalBytes) * 100) }));
}
