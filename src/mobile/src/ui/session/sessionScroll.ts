import type { StreamDraft } from "./transcriptStream.ts";

export const PINNED_THRESHOLD = 48;
export const JUMP_SHOW_THRESHOLD = 160;

export type FrozenViewport = {
  maxSeq: number | null;
  streamDraft: StreamDraft | null;
  working: boolean;
};

export type SessionScrollState = {
  pinned: boolean;
  dragging: boolean;
  jumping: boolean;
  offsetY: number;
  fresh: boolean;
};

export type AutoFollowReason =
  | "tail-message"
  | "stream-update"
  | "header-resize"
  | "viewport-resize"
  | "content-resize"
  | "load-earlier";

export const INITIAL_SCROLL_STATE: SessionScrollState = {
  pinned: true,
  dragging: false,
  jumping: false,
  offsetY: 0,
  fresh: false,
};

export function isPinnedToBottom(offsetY: number, threshold = PINNED_THRESHOLD): boolean {
  return Number.isFinite(offsetY) && offsetY <= threshold;
}

export function onUserDragBegin(state: SessionScrollState, offsetY: number): SessionScrollState {
  const clamped = Number.isFinite(offsetY) ? Math.max(0, offsetY) : state.offsetY;
  return {
    ...state,
    dragging: true,
    jumping: false,
    offsetY: clamped,
  };
}

export function onScrollPosition(state: SessionScrollState, offsetY: number): SessionScrollState {
  const clamped = Number.isFinite(offsetY) ? Math.max(0, offsetY) : state.offsetY;
  const nearBottom = isPinnedToBottom(clamped);
  if (state.jumping && !state.dragging) {
    if (nearBottom) {
      return {
        ...state,
        pinned: true,
        jumping: false,
        offsetY: clamped,
        fresh: false,
      };
    }
    return {
      ...state,
      offsetY: clamped,
    };
  }
  return {
    ...state,
    pinned: nearBottom,
    offsetY: clamped,
    fresh: nearBottom ? false : state.fresh,
  };
}

export function onUserDragEnd(
  state: SessionScrollState,
  offsetY: number,
  targetOffsetY?: number,
): SessionScrollState {
  const clamped = Number.isFinite(offsetY) ? Math.max(0, offsetY) : state.offsetY;
  const effective =
    typeof targetOffsetY === "number" && Number.isFinite(targetOffsetY) ? Math.max(clamped, targetOffsetY) : clamped;
  const nearBottom = isPinnedToBottom(effective);
  return {
    ...state,
    dragging: false,
    jumping: false,
    pinned: nearBottom,
    offsetY: clamped,
    fresh: nearBottom ? false : state.fresh,
  };
}

export function onScrollSettled(state: SessionScrollState, offsetY: number): SessionScrollState {
  const clamped = Number.isFinite(offsetY) ? Math.max(0, offsetY) : state.offsetY;
  const nearBottom = isPinnedToBottom(clamped);
  return {
    ...state,
    dragging: false,
    jumping: false,
    pinned: nearBottom,
    offsetY: clamped,
    fresh: nearBottom ? false : state.fresh,
  };
}

export function onJumpToLatest(state: SessionScrollState, animated: boolean): SessionScrollState {
  const needsAnimation = animated && !isPinnedToBottom(state.offsetY);
  return {
    ...state,
    pinned: true,
    dragging: false,
    jumping: needsAnimation,
    fresh: false,
  };
}

export function onJumpTimeout(state: SessionScrollState): SessionScrollState {
  if (!state.jumping) return state;
  return { ...state, jumping: false };
}

export function markFreshContent(state: SessionScrollState): SessionScrollState {
  if (state.pinned && !state.dragging) return state;
  return state.fresh ? state : { ...state, fresh: true };
}

export function shouldAutoFollow(state: SessionScrollState, reason: AutoFollowReason): boolean {
  if (reason === "load-earlier") return false;
  return state.pinned && !state.dragging;
}

export function shouldFreezeViewport(state: SessionScrollState): boolean {
  return !state.pinned || state.dragging;
}

export function keepReadingPosition(state: SessionScrollState, grownBelow: number): SessionScrollState | null {
  if (!shouldFreezeViewport(state)) return null;
  if (!Number.isFinite(grownBelow) || Math.abs(grownBelow) <= 0.5) return null;
  return { ...state, offsetY: Math.max(0, state.offsetY + grownBelow) };
}

export function shouldShowJumpButton(state: SessionScrollState): boolean {
  if (state.jumping) return false;
  if (state.offsetY > JUMP_SHOW_THRESHOLD) return true;
  return !state.pinned && state.fresh;
}

export function hasNewKey(prevKeys: ReadonlySet<string>, nextKeys: readonly string[]): boolean {
  for (const key of nextKeys) {
    if (!prevKeys.has(key)) return true;
  }
  return false;
}

export function nextFrozenViewport(
  current: FrozenViewport | null,
  shouldFreeze: boolean,
  live: FrozenViewport,
): FrozenViewport | null {
  if (!shouldFreeze) return null;
  return current ?? live;
}

export function filterMessagesForViewport<M extends { seq: number }>(
  messages: M[] | null,
  frozen: FrozenViewport | null,
): M[] | null {
  if (!messages || !frozen) return messages;
  const limit = frozen.maxSeq;
  if (limit === null) return [];
  return messages.filter((message) => message.seq <= limit);
}

export function selectStreamDraftForViewport(
  liveDraft: StreamDraft | null,
  frozen: FrozenViewport | null,
): StreamDraft | null {
  return frozen ? frozen.streamDraft : liveDraft;
}

export function selectWorkingForViewport(
  liveWorking: boolean,
  frozen: FrozenViewport | null,
): boolean {
  return frozen ? frozen.working : liveWorking;
}
