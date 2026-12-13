export type NoticeValues = Record<string, boolean | number | string>;

export function recalledValues<T extends NoticeValues>(stored: unknown, defaults: T): T {
  if (typeof stored !== "object" || stored === null) return defaults;
  const saved = stored as Record<string, unknown>;
  return Object.fromEntries(
    Object.entries(defaults).map(([key, fallback]) => [key, typeof saved[key] === typeof fallback ? saved[key] : fallback]),
  ) as T;
}
