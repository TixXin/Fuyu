function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatSyncTime(syncedAt: number | null | undefined, now = Date.now()): string {
  if (typeof syncedAt !== "number" || !Number.isFinite(syncedAt) || syncedAt <= 0) return "";
  const date = new Date(syncedAt);
  const current = new Date(now);
  if (Number.isNaN(date.getTime()) || Number.isNaN(current.getTime())) return "";
  const hhmm = `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  const sameYear = date.getFullYear() === current.getFullYear();
  const sameDay = sameYear && date.getMonth() === current.getMonth() && date.getDate() === current.getDate();
  if (sameDay) return hhmm;
  const mmdd = `${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
  if (sameYear) return `${mmdd} ${hhmm}`;
  return `${date.getFullYear()}-${mmdd} ${hhmm}`;
}

export function formatCacheBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
  if (bytes < 1024) return "< 1 KB";
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.round(kb)} KB`;
  return `${(kb / 1024).toFixed(1)} MB`;
}

export function resolveCacheBannerTime(input: {
  online: boolean;
  cachedAt: number | null | undefined;
  lastSyncedAt: number | null | undefined;
  isDemo: boolean;
}): number | null {
  if (input.isDemo) return null;
  if (typeof input.cachedAt === "number" && Number.isFinite(input.cachedAt) && input.cachedAt > 0) {
    return input.cachedAt;
  }
  if (!input.online && typeof input.lastSyncedAt === "number" && Number.isFinite(input.lastSyncedAt) && input.lastSyncedAt > 0) {
    return input.lastSyncedAt;
  }
  return null;
}

export function pickOldestSyncedAt(record: Record<string, number | null | undefined>): number | null {
  let oldest: number | null = null;
  for (const value of Object.values(record)) {
    if (typeof value !== "number" || !Number.isFinite(value) || value <= 0) continue;
    if (oldest === null || value < oldest) oldest = value;
  }
  return oldest;
}
