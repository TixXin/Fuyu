import type { MessagePreview } from "../messagePreview";

export type HeldPreview = { preview: MessagePreview; key: string; remaining: number; deadline: number | null };

export type SeenPreview = { preview: MessagePreview; key: string; since: number };

export type HeldPreviewState = {
  seen: SeenPreview | null;
  held: HeldPreview | null;
  hoverSince: number | null;
  touchedKey: string | null;
};

export const EMPTY_HELD_PREVIEW_STATE: HeldPreviewState = {
  seen: null,
  held: null,
  hoverSince: null,
  touchedKey: null,
};

export function previewKey(preview: MessagePreview) {
  return JSON.stringify([preview.source, preview.receivedAt, preview.title, preview.body]);
}

export function remainingAtHover(droppedAt: number, hoverStartedAt: number, shownSince: number) {
  return Math.max(0, droppedAt - Math.max(hoverStartedAt, shownSince));
}

export function heldOnHover(held: HeldPreview | null, inside: boolean, now: number): HeldPreview | null {
  if (!held) return held;
  if (inside) return held.deadline === null ? held : { ...held, remaining: Math.max(0, held.deadline - now), deadline: null };
  return held.deadline === null ? { ...held, deadline: now + held.remaining } : held;
}

export function syncHeldPreviewState(
  state: HeldPreviewState,
  preview: MessagePreview | null,
  active: boolean,
  now: number,
): HeldPreviewState {
  if (!active) {
    if (!state.seen && !state.held && state.hoverSince === null) return state;
    return { ...state, seen: null, held: null, hoverSince: null };
  }
  if (preview) {
    const key = previewKey(preview);
    if (state.seen?.key === key && state.held === null) return state;
    const since = state.seen?.key === key ? state.seen.since : now;
    return { ...state, seen: { preview, key, since }, held: null };
  }
  if (!state.seen) return state;
  const last = state.seen;
  if (state.hoverSince === null || state.touchedKey === last.key) {
    return { ...state, seen: null, held: null };
  }
  return {
    ...state,
    seen: null,
    held: {
      preview: last.preview,
      key: last.key,
      remaining: remainingAtHover(now, state.hoverSince, last.since),
      deadline: null,
    },
  };
}

export function hoverHeldPreviewState(state: HeldPreviewState, inside: boolean, now: number): HeldPreviewState {
  const hoverSince = inside ? (state.hoverSince ?? now) : null;
  const held = heldOnHover(state.held, inside, now);
  if (hoverSince === state.hoverSince && held === state.held) return state;
  return { ...state, hoverSince, held };
}

export function touchHeldPreviewState(state: HeldPreviewState): HeldPreviewState {
  const touchedKey = state.seen?.key ?? state.held?.key ?? null;
  if (touchedKey === state.touchedKey) return state;
  return { ...state, touchedKey };
}
