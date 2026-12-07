import { useLayoutEffect, useRef } from "react";
import { HIDE_TOOLTIP_EVENT } from "../../components/IconButtonTooltip";
import { dismissIslandOverlays } from "../../lib/island-overlay/dismissOverlays";

export function useCollapseOverlays(expanded: boolean): void {
  const wasExpandedRef = useRef(expanded);

  useLayoutEffect(() => {
    const wasExpanded = wasExpandedRef.current;
    wasExpandedRef.current = expanded;
    if (!wasExpanded || expanded) return;
    dismissIslandOverlays();
    window.dispatchEvent(new Event(HIDE_TOOLTIP_EVENT));
    const active = document.activeElement;
    if (active instanceof HTMLSelectElement && active.closest("#island-panel")) {
      active.blur();
    }
  }, [expanded]);
}
