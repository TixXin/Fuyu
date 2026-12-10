import { useCallback, useEffect, useState } from "react";
import { useIslandPowerMode } from "../../lib/refresh-scheduler/usePowerMode";
import type { PowerMode } from "../../lib/settings/types";
import type { IslandMode } from "./types";

export function useIslandActivity({
  powerMode,
  mode,
  previewOpen,
  isTucked,
  isPeeking,
}: {
  powerMode: PowerMode;
  mode: IslandMode;
  previewOpen: boolean;
  isTucked: boolean;
  isPeeking: boolean;
}) {
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(() => (typeof document !== "undefined" ? document.hasFocus() : false));

  useEffect(() => {
    if (typeof window === "undefined") return;
    const onFocus = () => setFocused(true);
    const onBlur = () => setFocused(false);
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
    };
  }, []);

  useEffect(() => {
    if (isTucked && !isPeeking) setHovered(false);
  }, [isPeeking, isTucked]);

  const onPointerHoverChange = useCallback((next: boolean) => {
    setHovered(next);
  }, []);

  const active = mode === "expanded" || previewOpen || isPeeking || (hovered && !isTucked) || focused;
  useIslandPowerMode(powerMode, active);
  return { active, onPointerHoverChange };
}
