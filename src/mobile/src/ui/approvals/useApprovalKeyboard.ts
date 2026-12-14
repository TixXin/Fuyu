import { useCallback, useEffect, useRef, useState, type ComponentRef } from "react";
import { Keyboard, Platform, useWindowDimensions, type FlatList, type KeyboardEvent, type View } from "react-native";
import { useReducedMotion } from "../useReducedMotion.ts";
import { computeKeyboardInset, shouldScrollForCardGrowth } from "./approvalKeyboard.ts";

export function useApprovalKeyboard<T>(itemCount: number) {
  const { height: windowHeight } = useWindowDimensions();
  const reducedMotion = useReducedMotion();
  const containerRef = useRef<ComponentRef<typeof View>>(null);
  const listRef = useRef<FlatList<T>>(null);
  const [inset, setInset] = useState(0);
  const insetRef = useRef(0);
  insetRef.current = inset;
  const activeIndexRef = useRef<number | null>(null);
  const cardHeightsRef = useRef<Map<string, number>>(new Map());
  const containerBottomRef = useRef<number | undefined>(undefined);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearTimer = useCallback(() => {
    if (!timerRef.current) return;
    clearTimeout(timerRef.current);
    timerRef.current = null;
  }, []);

  const scrollToIndex = useCallback(
    (index: number) => {
      if (index < 0 || index >= itemCount) return;
      listRef.current?.scrollToIndex({ index, viewPosition: 1, animated: !reducedMotion });
    },
    [itemCount, reducedMotion],
  );

  const scheduleScroll = useCallback(
    (index: number | null, delayMs = 60) => {
      if (index === null || index < 0 || index >= itemCount) return;
      clearTimer();
      timerRef.current = setTimeout(() => {
        timerRef.current = null;
        scrollToIndex(index);
      }, delayMs);
    },
    [itemCount, clearTimer, scrollToIndex],
  );

  const measureContainer = useCallback((then?: (bottom: number | undefined) => void) => {
    const node = containerRef.current;
    if (!node || typeof node.measureInWindow !== "function") {
      then?.(containerBottomRef.current);
      return;
    }
    node.measureInWindow((_x, y, _w, h) => {
      const bottom = Number.isFinite(y) && Number.isFinite(h) && h > 0 ? y + h : containerBottomRef.current;
      containerBottomRef.current = bottom;
      then?.(bottom);
    });
  }, []);

  useEffect(() => clearTimer, [clearTimer]);

  useEffect(() => {
    const showEvent = Platform.OS === "ios" ? "keyboardWillShow" : "keyboardDidShow";
    const hideEvent = Platform.OS === "ios" ? "keyboardWillHide" : "keyboardDidHide";
    const platform = Platform.OS === "ios" ? "ios" : Platform.OS === "android" ? "android" : "web";

    const applyShow = (event: KeyboardEvent) => {
      const keyboardHeight = event.endCoordinates?.height ?? 0;
      const keyboardScreenY = event.endCoordinates?.screenY;
      const update = (containerBottom: number | undefined) => {
        const next = computeKeyboardInset({
          keyboardHeight,
          keyboardScreenY,
          containerBottom,
          windowHeight,
          platform,
        });
        setInset(next);
        scheduleScroll(activeIndexRef.current, Platform.OS === "ios" ? 80 : 120);
      };
      if (insetRef.current === 0) {
        measureContainer(update);
      } else {
        update(containerBottomRef.current);
      }
    };

    const showSub = Keyboard.addListener(showEvent, applyShow);
    const didShowSub = Platform.OS === "ios" ? Keyboard.addListener("keyboardDidShow", applyShow) : null;
    const hideSub = Keyboard.addListener(hideEvent, () => {
      clearTimer();
      setInset(0);
    });
    return () => {
      showSub.remove();
      didShowSub?.remove();
      hideSub.remove();
    };
  }, [windowHeight, measureContainer, scheduleScroll, clearTimer]);

  const onContainerLayout = useCallback(() => {
    if (insetRef.current === 0) measureContainer();
  }, [measureContainer]);

  const markActive = useCallback((index: number) => {
    activeIndexRef.current = index;
  }, []);

  const onCardLayout = useCallback(
    (key: string, index: number, height: number) => {
      const prev = cardHeightsRef.current.get(key);
      cardHeightsRef.current.set(key, height);
      if (activeIndexRef.current === index && shouldScrollForCardGrowth({ keyboardInset: insetRef.current, prevHeight: prev, nextHeight: height })) {
        scheduleScroll(index, 40);
      }
    },
    [scheduleScroll],
  );

  const onScrollToIndexFailed = useCallback(
    (info: { index: number; averageItemLength: number }) => {
      listRef.current?.scrollToOffset({ offset: Math.max(0, info.averageItemLength * info.index), animated: false });
      scheduleScroll(info.index, 80);
    },
    [scheduleScroll],
  );

  return {
    containerRef,
    listRef,
    inset,
    onContainerLayout,
    markActive,
    onCardLayout,
    onScrollToIndexFailed,
  };
}
