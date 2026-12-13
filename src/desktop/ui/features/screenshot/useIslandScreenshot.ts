import { useCallback } from "react";
import { startScreenshot } from "./api";
import { startDelayedScreenshot } from "./delay/api";
import { useScreenshotSettings } from "./useScreenshotSettings";
import { getErrorMessage } from "../../utils/error";

const COLLAPSE_MS = 260;

export function useIslandScreenshot(enabled: boolean, collapseIsland: () => void) {
  const [settings] = useScreenshotSettings();

  const start = useCallback(() => {
    collapseIsland();
    window.setTimeout(() => {
      startScreenshot("region").catch((error: unknown) => console.error("Failed to start a screenshot", getErrorMessage(error)));
    }, COLLAPSE_MS);
  }, [collapseIsland]);

  const startDelayed = useCallback((seconds?: number) => {
    collapseIsland();
    startDelayedScreenshot(seconds).catch((error: unknown) => console.error("Failed to start a delayed screenshot", getErrorMessage(error)));
  }, [collapseIsland]);

  return { settings, start: enabled ? start : null, startDelayed: enabled ? startDelayed : null };
}
