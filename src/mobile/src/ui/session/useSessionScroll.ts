import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { Keyboard, Platform, type FlatList, type LayoutChangeEvent, type NativeScrollEvent, type NativeSyntheticEvent } from "react-native";
import { hasFreshTailMessage } from "./sessionControl.ts";
import {
  hasNewKey,
  INITIAL_SCROLL_STATE,
  markFreshContent,
  nextFrozenViewport,
  keepReadingPosition,
  onJumpTimeout,
  onJumpToLatest,
  onScrollPosition,
  onScrollSettled,
  onUserDragBegin,
  onUserDragEnd,
  shouldAutoFollow,
  shouldFreezeViewport,
  shouldShowJumpButton,
  type AutoFollowReason,
  type FrozenViewport,
  type SessionScrollState,
} from "./sessionScroll.ts";
import type { StreamDraft } from "./transcriptStream.ts";
import type { TurnRow } from "./turns.ts";

const JUMP_TIMEOUT_MS = 650;

type UiState = {
  showJump: boolean;
  fresh: boolean;
  frozen: FrozenViewport | null;
};

function toUi(state: SessionScrollState, frozen: FrozenViewport | null): UiState {
  return {
    showJump: shouldShowJumpButton(state),
    fresh: state.fresh,
    frozen,
  };
}

type Params = {
  listRef: RefObject<FlatList<TurnRow> | null>;
  sessionKey: string;
  latestSeq: number | null;
  streamDraft: StreamDraft | null;
  streamKey: string | null;
  working: boolean;
  approvalKeys: readonly string[];
  loadingEarlier: boolean;
  reducedMotion: boolean;
};

export function useSessionScroll({
  listRef,
  sessionKey,
  latestSeq,
  streamDraft,
  streamKey,
  working,
  approvalKeys,
  loadingEarlier,
  reducedMotion,
}: Params) {
  const stateRef = useRef<SessionScrollState>(INITIAL_SCROLL_STATE);
  const frozenRef = useRef<FrozenViewport | null>(null);
  const liveRef = useRef<FrozenViewport>({ maxSeq: latestSeq, streamDraft, working });
  liveRef.current = { maxSeq: latestSeq, streamDraft, working };
  const [ui, setUi] = useState<UiState>(() => toUi(INITIAL_SCROLL_STATE, null));
  const seenLatestSeq = useRef<number | null>(null);
  const seenStreamKey = useRef<string | null>(null);
  const seenApprovals = useRef<Set<string>>(new Set());
  const headerHeightRef = useRef(0);
  const trayHeightRef = useRef(0);
  const composerHeightRef = useRef(0);
  const contentHeightRef = useRef(0);
  const loadingEarlierRef = useRef(loadingEarlier);
  loadingEarlierRef.current = loadingEarlier;
  const jumpTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const commit = useCallback((next: SessionScrollState) => {
    stateRef.current = next;
    const nextFrozen = nextFrozenViewport(frozenRef.current, shouldFreezeViewport(next), liveRef.current);
    frozenRef.current = nextFrozen;
    const nextUi = toUi(next, nextFrozen);
    setUi((prev) =>
      prev.showJump === nextUi.showJump &&
      prev.fresh === nextUi.fresh &&
      prev.frozen === nextUi.frozen
        ? prev
        : nextUi,
    );
  }, []);

  const clearJumpTimer = useCallback(() => {
    if (jumpTimerRef.current) {
      clearTimeout(jumpTimerRef.current);
      jumpTimerRef.current = null;
    }
  }, []);

  const snapToBottom = useCallback(() => {
    listRef.current?.scrollToOffset({ offset: 0, animated: false });
  }, [listRef]);

  const followIfPinned = useCallback(
    (reason: AutoFollowReason) => {
      if (shouldAutoFollow(stateRef.current, reason)) snapToBottom();
    },
    [snapToBottom],
  );

  useEffect(() => {
    clearJumpTimer();
    seenLatestSeq.current = null;
    seenStreamKey.current = null;
    seenApprovals.current = new Set();
    headerHeightRef.current = 0;
    trayHeightRef.current = 0;
    composerHeightRef.current = 0;
    contentHeightRef.current = 0;
    commit(INITIAL_SCROLL_STATE);
  }, [sessionKey, clearJumpTimer, commit]);

  useEffect(() => clearJumpTimer, [clearJumpTimer]);

  useEffect(() => {
    const grew = hasFreshTailMessage(seenLatestSeq.current, latestSeq, true);
    if (latestSeq !== null && (seenLatestSeq.current === null || latestSeq > seenLatestSeq.current)) {
      seenLatestSeq.current = latestSeq;
    }
    if (!grew) return;
    if (shouldAutoFollow(stateRef.current, "tail-message")) {
      snapToBottom();
    } else {
      commit(markFreshContent(stateRef.current));
    }
  }, [latestSeq, snapToBottom, commit]);

  useEffect(() => {
    if (!streamKey) {
      seenStreamKey.current = null;
      return;
    }
    if (seenStreamKey.current === streamKey) return;
    seenStreamKey.current = streamKey;
    if (shouldAutoFollow(stateRef.current, "stream-update")) {
      snapToBottom();
    } else {
      commit(markFreshContent(stateRef.current));
    }
  }, [streamKey, snapToBottom, commit]);

  const approvalSignature = approvalKeys.join("\u0000");
  useEffect(() => {
    const arrived = hasNewKey(seenApprovals.current, approvalKeys);
    seenApprovals.current = new Set(approvalKeys);
    if (!arrived) return;
    if (shouldAutoFollow(stateRef.current, "header-resize")) {
      snapToBottom();
    } else {
      commit(markFreshContent(stateRef.current));
    }
  }, [approvalSignature, approvalKeys, snapToBottom, commit]);

  useEffect(() => {
    const events = Platform.OS === "ios" ? (["keyboardWillShow", "keyboardDidShow"] as const) : (["keyboardDidShow"] as const);
    const subs = events.map((name) => Keyboard.addListener(name, () => followIfPinned("viewport-resize")));
    return () => {
      for (const sub of subs) sub.remove();
    };
  }, [followIfPinned]);

  const onScrollBeginDrag = useCallback(
    (event: NativeSyntheticEvent<NativeScrollEvent>) => {
      clearJumpTimer();
      commit(onUserDragBegin(stateRef.current, event.nativeEvent.contentOffset.y));
    },
    [clearJumpTimer, commit],
  );

  const onScroll = useCallback(
    (event: NativeSyntheticEvent<NativeScrollEvent>) => {
      const next = onScrollPosition(stateRef.current, event.nativeEvent.contentOffset.y);
      if (!next.jumping) clearJumpTimer();
      commit(next);
    },
    [clearJumpTimer, commit],
  );

  const onScrollEndDrag = useCallback(
    (event: NativeSyntheticEvent<NativeScrollEvent>) => {
      const target = event.nativeEvent.targetContentOffset?.y;
      commit(onUserDragEnd(stateRef.current, event.nativeEvent.contentOffset.y, target));
    },
    [commit],
  );

  const onMomentumScrollEnd = useCallback(
    (event: NativeSyntheticEvent<NativeScrollEvent>) => {
      clearJumpTimer();
      commit(onScrollSettled(stateRef.current, event.nativeEvent.contentOffset.y));
    },
    [clearJumpTimer, commit],
  );

  const onResizeBelow = useCallback(
    (heightRef: { current: number }, nextHeight: number, reason: AutoFollowReason) => {
      const grown = nextHeight - heightRef.current;
      heightRef.current = nextHeight;
      const kept = keepReadingPosition(stateRef.current, grown);
      if (kept) {
        commit(kept);
        listRef.current?.scrollToOffset({ offset: kept.offsetY, animated: false });
      } else if (Math.abs(grown) > 0.5) {
        followIfPinned(reason);
      }
    },
    [commit, followIfPinned, listRef],
  );

  const onHeaderLayout = useCallback(
    (event: LayoutChangeEvent) => onResizeBelow(headerHeightRef, event.nativeEvent.layout.height, "header-resize"),
    [onResizeBelow],
  );

  const onTrayLayout = useCallback(
    (event: LayoutChangeEvent) => onResizeBelow(trayHeightRef, event.nativeEvent.layout.height, "viewport-resize"),
    [onResizeBelow],
  );

  const onComposerLayout = useCallback(
    (event: LayoutChangeEvent) => {
      const nextHeight = event.nativeEvent.layout.height;
      const prevHeight = composerHeightRef.current;
      composerHeightRef.current = nextHeight;
      if (prevHeight > 0 && Math.abs(nextHeight - prevHeight) > 0.5) followIfPinned("viewport-resize");
    },
    [followIfPinned],
  );

  const onContentSizeChange = useCallback(
    (_width: number, height: number) => {
      const prevHeight = contentHeightRef.current;
      contentHeightRef.current = height;
      if (loadingEarlierRef.current || Math.abs(height - prevHeight) <= 0.5) return;
      if (stateRef.current.offsetY > 0) followIfPinned("content-resize");
    },
    [followIfPinned],
  );

  const jumpToLatest = useCallback(() => {
    const animated = !reducedMotion;
    const next = onJumpToLatest(stateRef.current, animated);
    clearJumpTimer();
    commit(next);
    listRef.current?.scrollToOffset({ offset: 0, animated });
    if (next.jumping) {
      jumpTimerRef.current = setTimeout(() => {
        jumpTimerRef.current = null;
        commit(onJumpTimeout(stateRef.current));
      }, JUMP_TIMEOUT_MS);
    }
  }, [reducedMotion, clearJumpTimer, commit, listRef]);

  return {
    showJump: ui.showJump,
    fresh: ui.fresh,
    frozen: ui.frozen,
    onScroll,
    onScrollBeginDrag,
    onScrollEndDrag,
    onMomentumScrollEnd,
    onHeaderLayout,
    onTrayLayout,
    onComposerLayout,
    onContentSizeChange,
    jumpToLatest,
  };
}
