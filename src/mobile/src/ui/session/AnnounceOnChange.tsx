import { useEffect, useRef } from "react";
import { Platform } from "react-native";
import { announcePolite } from "../useStatusAnnouncements.ts";
import { changeAnnouncement } from "./liveAnnounce.ts";

export function AnnounceOnChange({ text }: { text: string }) {
  const last = useRef<string | null>(null);
  useEffect(() => {
    const spoken = changeAnnouncement(last.current, text);
    last.current = text;
    if (spoken && Platform.OS === "android") announcePolite(spoken);
  }, [text]);
  return null;
}
