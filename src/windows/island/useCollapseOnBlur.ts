import { useEffect, useLayoutEffect, useRef } from "react";
import { islandIsForeground, listenIslandFocus } from "./api";
import { watchCollapseOnBlur } from "./collapseOnBlur";
import { isIslandHeld } from "./islandHold";
import { isClickFocusPending } from "./useClickFocus";

export function useCollapseOnBlur(expanded: boolean, onCollapse: () => void) {
  const onCollapseRef = useRef(onCollapse);
  useLayoutEffect(() => {
    onCollapseRef.current = onCollapse;
  });

  useEffect(() => {
    if (!expanded) return;
    return watchCollapseOnBlur({
      isForeground: islandIsForeground,
      isHeld: isIslandHeld,
      isFocusPending: isClickFocusPending,
      listenFocus: listenIslandFocus,
      onCollapse: () => onCollapseRef.current(),
    });
  }, [expanded]);
}
