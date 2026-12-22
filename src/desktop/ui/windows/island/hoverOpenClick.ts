export const HOVER_OPEN_CLICK_GRACE_MS = 500;

let hoverOpenedAt: number | null = null;

export function pressConfirmsHoverOpen(openedAt: number | null, pressedAt: number | null): boolean {
  return openedAt !== null
    && pressedAt !== null
    && pressedAt >= openedAt
    && pressedAt - openedAt <= HOVER_OPEN_CLICK_GRACE_MS;
}

export function noteHoverOpen(at: number = performance.now()) {
  hoverOpenedAt = at;
}

export function forgetHoverOpen() {
  hoverOpenedAt = null;
}

export function takeHoverOpenConfirmation(pressedAt: number | null): boolean {
  const confirmed = pressConfirmsHoverOpen(hoverOpenedAt, pressedAt);
  hoverOpenedAt = null;
  return confirmed;
}
