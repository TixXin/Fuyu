import { useEffect, useRef, type ComponentRef, type RefObject } from "react";
import { Keyboard, View } from "react-native";
import { placeMoved } from "./approvalGate.ts";
import { announceShift } from "./shiftClock.ts";

export function useWindowShift(ref: RefObject<ComponentRef<typeof View> | null>): () => void {
  const last = useRef<{ y: number; height: number } | null>(null);
  useEffect(() => {
    const subs = (["keyboardDidShow", "keyboardDidHide", "keyboardDidChangeFrame"] as const).map((name) => Keyboard.addListener(name, announceShift));
    return () => subs.forEach((sub) => sub.remove());
  }, []);
  return () => {
    ref.current?.measureInWindow((_x, y, _w, height) => {
      const before = last.current;
      last.current = { y, height };
      if (before && (placeMoved(before.y, y) || placeMoved(before.height, height))) announceShift();
    });
  };
}
