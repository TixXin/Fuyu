export const RETENTION_OPTIONS = [0, 3, 7, 30, 90] as const;

export interface HistorySettings {
  retentionDays: number;
  excludedProviders: string[];
  includeRemote: boolean;
  recordTitle: boolean;
  followHidden: boolean;
}

export const DEFAULT_SETTINGS: HistorySettings = {
  retentionDays: 7,
  excludedProviders: [],
  includeRemote: true,
  recordTitle: true,
  followHidden: true,
};

export interface HistoryRecord {
  day: string;
  key: string;
  provider: string;
  sessionId: string;
  title: string | null;
  cwd: string | null;
  phase: string;
  model: string | null;
  remoteHost: string | null;
  firstSeen: number;
  updatedAt: number;
}

export interface HistoryState {
  settings: HistorySettings;
  settingsLost: boolean;
  records: HistoryRecord[];
  at: number;
}

export const LOST_SETTINGS: HistorySettings = { ...DEFAULT_SETTINGS, retentionDays: Math.max(...RETENTION_OPTIONS) };

export const METHODS = {
  getState: "getState",
  setSettings: "setSettings",
  focus: "focus",
} as const;

export const TOPICS = {
  changed: "changed",
} as const;

export const MAX_RECORDS = 5000;

export function normalizeSettings(input: unknown, base: HistorySettings = DEFAULT_SETTINGS): HistorySettings {
  const raw = input && typeof input === "object" ? (input as Record<string, unknown>) : {};
  const days = typeof raw.retentionDays === "number" ? raw.retentionDays : base.retentionDays;
  const excluded = Array.isArray(raw.excludedProviders)
    ? raw.excludedProviders.filter((item): item is string => typeof item === "string")
    : base.excludedProviders;
  return {
    retentionDays: RETENTION_OPTIONS.some((option) => option === days) ? days : base.retentionDays,
    excludedProviders: [...new Set(excluded)],
    includeRemote: typeof raw.includeRemote === "boolean" ? raw.includeRemote : base.includeRemote,
    recordTitle: typeof raw.recordTitle === "boolean" ? raw.recordTitle : base.recordTitle,
    followHidden: typeof raw.followHidden === "boolean" ? raw.followHidden : base.followHidden,
  };
}

export function dayKey(ms: number): string {
  const date = new Date(ms);
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${day}`;
}

export function daysBefore(now: number, days: number): string {
  const date = new Date(now);
  return dayKey(new Date(date.getFullYear(), date.getMonth(), date.getDate() - days).getTime());
}

export function cutoffDay(now: number, retentionDays: number): string {
  return daysBefore(now, retentionDays - 1);
}

export function matchesQuery(record: HistoryRecord, keyword: string): boolean {
  if (!keyword) return true;
  const haystack = `${record.title ?? ""}\n${record.cwd ?? ""}\n${record.model ?? ""}\n${record.remoteHost ?? ""}\n${record.sessionId}`.toLowerCase();
  return haystack.includes(keyword);
}

export function groupByDay(records: HistoryRecord[]): { day: string; records: HistoryRecord[] }[] {
  const groups = new Map<string, HistoryRecord[]>();
  for (const record of records) {
    const list = groups.get(record.day);
    if (list) list.push(record);
    else groups.set(record.day, [record]);
  }
  return [...groups.entries()]
    .sort((a, b) => (a[0] < b[0] ? 1 : -1))
    .map(([day, list]) => ({ day, records: list.sort((a, b) => b.updatedAt - a.updatedAt) }));
}
