export const PINNED_BAR_HEIGHT = 44;

export function computePinnedTrayMaxHeight(input: {
  bodyHeight: number;
  keyboardOpen: boolean;
  expanded: boolean;
}): number {
  if (!input.expanded) return 0;
  if (!Number.isFinite(input.bodyHeight) || input.bodyHeight <= 0) return 280;
  const minChat = input.keyboardOpen ? 120 : 180;
  const maxByReserve = Math.max(140, Math.round(input.bodyHeight - minChat - PINNED_BAR_HEIGHT));
  const maxByShare = Math.round(input.bodyHeight * 0.58);
  return Math.max(120, Math.min(maxByReserve, maxByShare));
}

export function hasArrivedApproval(prevKeys: readonly string[], nextKeys: readonly string[]): boolean {
  if (nextKeys.length === 0) return false;
  const prev = new Set(prevKeys);
  for (const key of nextKeys) {
    if (!prev.has(key)) return true;
  }
  return false;
}
