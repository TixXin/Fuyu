import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { visibleLines } from "../../features/plugin-kernel/islandContributions";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { useTranslation } from "../../i18n";
import { screenRoom } from "../../lib/settings/panelRoom";
import type { CollapsedWidthMode } from "../../lib/settings/types";
import { collapsedWidth } from "./collapsedWidth";
import { collapsedFit } from "./collapsedFitStore";
import { collapsedContent } from "./collapsedContent";
import { maxCollapsedIslandWidth, maxNotchWingWidth } from "./layout";
import type { CollapsedSlots } from "./types";

function useScreenRoomWidth() {
  const [width, setWidth] = useState(() => screenRoom().width);
  useEffect(() => {
    if (!isTauri()) return;
    const read = () => setWidth(screenRoom().width);
    let stops: Promise<(() => void) | null>[] = [];
    try {
      const appWindow = getCurrentWindow();
      stops = [appWindow.onMoved(read), appWindow.onScaleChanged(read)].map((stop) => stop.catch(() => null));
    } catch {
      return;
    }
    read();
    return () => {
      for (const stop of stops) void stop.then((unlisten) => unlisten?.());
    };
  }, []);
  return width;
}

export function useCollapsedBarCap(scale: number, widthExtra: number, onTaskbar: boolean, widthMode: CollapsedWidthMode = "auto") {
  const roomWidth = useScreenRoomWidth();
  return maxCollapsedIslandWidth(scale, { widthExtra, onTaskbar, roomWidth }, onTaskbar ? "auto" : widthMode);
}

export function useNotchWingCap(scale: number, notchWidth?: number) {
  const roomWidth = useScreenRoomWidth();
  return maxNotchWingWidth(scale, { notchWidth, roomWidth });
}

type CollapsedWidthInput = {
  barText: boolean;
  noticeText: string | null;
  showTitle: boolean;
  widthExtra: number;
  widthMode?: CollapsedWidthMode;
  fixedWidth?: number;
  stripPercent?: number;
  collapsedScale?: number;
  peeking: boolean;
  slots: CollapsedSlots;
  cap?: number;
  growWidth?: number;
};

export function useCollapsedWidth({ barText, noticeText, showTitle, widthExtra, widthMode = "auto", fixedWidth, stripPercent, collapsedScale = 1, peeking, slots, cap, growWidth = 0 }: CollapsedWidthInput) {
  const t = useTranslation();
  const roomWidth = useScreenRoomWidth();
  const { lines, alerts } = useIslandContributed();
  const fitWidth = useSyncExternalStore(collapsedFit.subscribe, collapsedFit.total);
  const overflowHeld = useSyncExternalStore(collapsedFit.subscribe, collapsedFit.isHeld);
  const contentWidth = useSyncExternalStore(collapsedContent.subscribe, collapsedContent.total);
  const contentLinearWidth = useSyncExternalStore(collapsedContent.subscribe, collapsedContent.linear);
  const contentHasCenter = useSyncExternalStore(collapsedContent.subscribe, collapsedContent.hasCenter);
  const alerted = alerts.size > 0;
  return useMemo(() => collapsedWidth({
    lines: visibleLines(lines, barText),
    noticeText,
    appName: t.island.appName,
    showTitle: barText && showTitle,
    widthExtra,
    widthMode,
    fixedWidth,
    stripPercent,
    collapsedScale,
    roomWidth,
    peeking,
    center: Boolean(slots.center),
    centerWidth: slots.centerWidth ?? 0,
    sideWidth: slots.sideWidth ?? 0,
    fitWidth: fitWidth + Math.max(0, growWidth),
    contentWidth: growWidth > 0 ? 0 : contentWidth,
    contentLinearWidth: growWidth > 0 ? 0 : contentLinearWidth,
    contentHasCenter,
    overflowHeld,
    alerted,
    cap,
    viewportWidth: window.innerWidth,
    devicePixelRatio: window.devicePixelRatio,
  }), [lines, barText, noticeText, t, showTitle, widthExtra, widthMode, fixedWidth, stripPercent, collapsedScale, roomWidth, peeking, slots, fitWidth, contentWidth, contentLinearWidth, contentHasCenter, overflowHeld, alerted, cap, growWidth]);
}
