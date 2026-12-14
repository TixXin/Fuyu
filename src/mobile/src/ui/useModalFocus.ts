import { useEffect, useRef, type ComponentRef, type RefObject } from "react";
import { AccessibilityInfo, findNodeHandle, Platform, type Text, type View } from "react-native";

const FOCUS_DELAY_MS = 120;

type NativeTarget = Parameters<typeof findNodeHandle>[0];
export type FocusTarget = ComponentRef<typeof View> | ComponentRef<typeof Text>;
export type FocusTargetRef = RefObject<FocusTarget | null>;

export function useFocusTarget() {
  return useRef<ComponentRef<typeof View> | null>(null);
}

function focusNode(target: FocusTarget | null | undefined): void {
  if (!target || Platform.OS === "web") return;
  if (typeof findNodeHandle !== "function" || typeof AccessibilityInfo.setAccessibilityFocus !== "function") return;
  try {
    const tag = findNodeHandle(target as unknown as NativeTarget);
    if (typeof tag === "number") AccessibilityInfo.setAccessibilityFocus(tag);
  } catch {
    return;
  }
}

export function useModalFocus(visible: boolean, returnFocusRef?: FocusTargetRef) {
  const initialFocusRef = useRef<ComponentRef<typeof Text> | null>(null);
  const wasVisible = useRef(false);
  const returnRef = useRef(returnFocusRef);
  returnRef.current = returnFocusRef;

  useEffect(() => {
    if (visible && !wasVisible.current) {
      wasVisible.current = true;
      const timer = setTimeout(() => focusNode(initialFocusRef.current), FOCUS_DELAY_MS);
      return () => clearTimeout(timer);
    }
    if (!visible && wasVisible.current) {
      wasVisible.current = false;
      const timer = setTimeout(() => focusNode(returnRef.current?.current), FOCUS_DELAY_MS);
      return () => clearTimeout(timer);
    }
    return undefined;
  }, [visible]);

  useEffect(() => {
    return () => {
      if (wasVisible.current) {
        wasVisible.current = false;
        setTimeout(() => focusNode(returnRef.current?.current), FOCUS_DELAY_MS);
      }
    };
  }, []);

  return initialFocusRef;
}
