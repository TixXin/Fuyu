import type { ProcessKind } from "./appUsage.ts";
import type { RowDot } from "./pluginRowStatus.ts";
import type { PluginUsage } from "./usePluginHostStatus.ts";

export type MonitorFilter = "all" | "plugins" | "builtins" | "issues";
export type MonitorSortKey = "default" | "cpu" | "apply" | "resources" | "errors" | "name";
export type SortDirection = "desc" | "asc";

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
  let totalErrors = 0;
  for (const row of rows) {
    if (row.dot === "ok") running += 1;
    if (row.builtin) builtins += 1;
    else plugins += 1;
    if (isIssueRow(row)) issues += 1;
    if (row.usage) {
      if (row.usage.cpuMs > maxCpuMs) maxCpuMs = row.usage.cpuMs;
      totalErrors += row.usage.errors;
    }
  }
  return { total: rows.length, running, plugins, builtins, issues, maxCpuMs, totalErrors };
}

export function filterMonitorRows(rows: readonly MonitorRow[], filter: MonitorFilter, query: string): MonitorRow[] {
  const needle = query.trim().toLowerCase();
  return rows.filter((row) => {
    if (filter === "plugins" && row.builtin) return false;
    if (filter === "builtins" && !row.builtin) return false;
    if (filter === "issues" && !isIssueRow(row)) return false;
    if (!needle) return true;
    return row.name.toLowerCase().includes(needle) || row.id.toLowerCase().includes(needle);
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

export function heapRatio(heapUsedBytes: number, rssBytes: number): number {
  if (heapUsedBytes <= 0 || rssBytes <= 0) return 0;
  return Math.min(1, heapUsedBytes / rssBytes);
}

export function memoryShares(groups: readonly { kind: ProcessKind; memoryBytes: number }[], totalBytes: number): { kind: ProcessKind; percent: number }[] {
  if (totalBytes <= 0) return [];
  return groups
    .filter((group) => group.memoryBytes > 0)
    .map((group) => ({ kind: group.kind, percent: Math.min(100, (group.memoryBytes / totalBytes) * 100) }));
}
