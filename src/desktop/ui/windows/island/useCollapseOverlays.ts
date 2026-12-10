import { useCollapseOverlayDismiss } from "../../lib/island-overlay/dismissOverlays";
import { closeIslandMenu } from "./api";

export function useCollapseOverlays(expanded: boolean): void {
  useCollapseOverlayDismiss(expanded, {
    containerSelector: "#island-panel",
    onNativeDismiss: () => {
      void closeIslandMenu().catch(() => undefined);
    },
  });
}
