export const DEFAULT_STALE_MS = 600_000;
export const SHOWN_ITEMS = 5;

export type Freshness = { at: number; stale: boolean } | null;

export function freshness(updatedAt: number | null, staleAfterMs: number | undefined, now: number): Freshness {
  if (updatedAt === null || !Number.isFinite(updatedAt)) return null;
  const limit = staleAfterMs && staleAfterMs > 0 ? staleAfterMs : DEFAULT_STALE_MS;
  return { at: updatedAt, stale: now - updatedAt > limit };
}

export function canRefresh(methods: { name: string }[]): boolean {
  return methods.some((method) => method.name === "refresh");
}

export function overflow(total: number): number {
  return Math.max(0, total - SHOWN_ITEMS);
}
