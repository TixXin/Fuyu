import {
  parsePluginGestureAction,
  type CollapsedGestureBinding,
} from "./types.ts";

export const WHEEL_GESTURE_THROTTLE_MS = 220;
export const WHEEL_GESTURE_MIN_DELTA = 4;

export type WheelGestureDirection = "wheelUp" | "wheelDown";

export type WheelGestureThrottle = {
  consume: (deltaY: number, now: number) => WheelGestureDirection | null;
  reset: () => void;
};

export function createWheelGestureThrottle(
  intervalMs = WHEEL_GESTURE_THROTTLE_MS,
  minDelta = WHEEL_GESTURE_MIN_DELTA,
): WheelGestureThrottle {
  let lastTriggeredAt = Number.NEGATIVE_INFINITY;
  return {
    consume(deltaY, now) {
      if (!Number.isFinite(deltaY) || Math.abs(deltaY) < minDelta) return null;
      if (now - lastTriggeredAt < intervalMs) return null;
      lastTriggeredAt = now;
      return deltaY < 0 ? "wheelUp" : "wheelDown";
    },
    reset() {
      lastTriggeredAt = Number.NEGATIVE_INFINITY;
    },
  };
}

export type CollapsedGestureExecutor = {
  toggleExpand: () => void | Promise<void>;
  mediaPlayPause: () => void | Promise<void>;
  mediaPrevious: () => void | Promise<void>;
  mediaNext: () => void | Promise<void>;
  openSearch: () => void | Promise<void>;
  screenshot: () => void | Promise<void>;
  volumeUp: () => void | Promise<void>;
  volumeDown: () => void | Promise<void>;
  runPluginCommand: (pluginId: string, commandId: string) => void | Promise<void>;
};

export async function dispatchCollapsedGesture(
  binding: CollapsedGestureBinding,
  executor: CollapsedGestureExecutor,
): Promise<boolean> {
  if (binding === "none") return false;
  switch (binding) {
    case "toggle-expand":
      await executor.toggleExpand();
      return true;
    case "media-play-pause":
      await executor.mediaPlayPause();
      return true;
    case "media-previous":
      await executor.mediaPrevious();
      return true;
    case "media-next":
      await executor.mediaNext();
      return true;
    case "open-search":
      await executor.openSearch();
      return true;
    case "screenshot":
      await executor.screenshot();
      return true;
    case "volume-up":
      await executor.volumeUp();
      return true;
    case "volume-down":
      await executor.volumeDown();
      return true;
    default: {
      const parsed = parsePluginGestureAction(binding);
      if (!parsed) return false;
      await executor.runPluginCommand(parsed.pluginId, parsed.commandId);
      return true;
    }
  }
}
