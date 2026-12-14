export function computeKeyboardInset(input: {
  keyboardHeight: number;
  keyboardScreenY?: number;
  containerBottom?: number;
  windowHeight: number;
  platform: "ios" | "android" | "web";
}): number {
  if (!Number.isFinite(input.keyboardHeight) || input.keyboardHeight <= 0) return 0;
  const windowHeight = Number.isFinite(input.windowHeight) && input.windowHeight > 0 ? input.windowHeight : 844;
  if (typeof input.containerBottom === "number" && Number.isFinite(input.containerBottom) && input.containerBottom > 0) {
    const hasScreenY = typeof input.keyboardScreenY === "number" && Number.isFinite(input.keyboardScreenY) && input.keyboardScreenY > 0;
    const keyboardTop = hasScreenY ? (input.keyboardScreenY as number) : windowHeight - input.keyboardHeight;
    const overlap = Math.round(input.containerBottom - keyboardTop);
    if (overlap > 0) return overlap;
    if (input.platform === "android" && !hasScreenY && input.containerBottom >= windowHeight - 4) {
      return Math.round(input.keyboardHeight);
    }
    return 0;
  }
  return Math.max(0, Math.round(input.keyboardHeight));
}

export function shouldScrollForCardGrowth(input: {
  keyboardInset: number;
  prevHeight: number | undefined;
  nextHeight: number;
}): boolean {
  if (input.keyboardInset <= 0) return false;
  if (typeof input.prevHeight !== "number" || !Number.isFinite(input.prevHeight)) return false;
  return Number.isFinite(input.nextHeight) && input.nextHeight > input.prevHeight + 4;
}
