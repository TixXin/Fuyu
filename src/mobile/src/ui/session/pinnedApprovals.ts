export const PINNED_BAR_HEIGHT = 44;

export function computePinnedTrayMaxHeight(input: {
  bodyHeight: number;
  keyboardOpen: boolean;
  expanded: boolean;
  editing?: boolean;
}): number {
  if (!input.expanded) return 0;
  if (!Number.isFinite(input.bodyHeight) || input.bodyHeight <= 0) return 280;
  if (input.editing) return Math.max(120, Math.round(input.bodyHeight - PINNED_BAR_HEIGHT));
  const minChat = input.keyboardOpen ? 120 : 180;
  const maxByReserve = Math.max(140, Math.round(input.bodyHeight - minChat - PINNED_BAR_HEIGHT));
  const maxByShare = Math.round(input.bodyHeight * 0.58);
  return Math.max(120, Math.min(maxByReserve, maxByShare));
}

export function revealOffset(card: { y: number; height: number }, viewportHeight: number): number {
  return Math.max(0, Math.round(card.y + card.height - viewportHeight));
}

export function hasArrivedApproval(prevKeys: readonly string[], nextKeys: readonly string[]): boolean {
  if (nextKeys.length === 0) return false;
  const prev = new Set(prevKeys);
  for (const key of nextKeys) {
    if (!prev.has(key)) return true;
  }
  return false;
}
