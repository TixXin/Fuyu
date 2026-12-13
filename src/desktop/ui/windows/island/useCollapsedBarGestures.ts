import { useCallback, useEffect, useMemo, useRef, type MouseEvent, type RefObject } from "react";
import { commandsV1, mediaV1, searchV1, systemControlV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { runIslandAction } from "../../features/plugin-kernel/useIslandContributions";
import {
  createWheelGestureThrottle,
  dispatchCollapsedGesture,
  type CollapsedGestureExecutor,
} from "../../lib/collapsed-gestures/dispatch.ts";
import type { CollapsedGestureBinding } from "../../lib/collapsed-gestures/types.ts";
import { useCollapsedGestures } from "../../lib/collapsed-gestures/useCollapsedGestures.ts";
import type { IslandPage } from "./types";

const mediaClient = windowServices.get(mediaV1);
const searchClient = windowServices.get(searchV1);
const systemControlClient = windowServices.get(systemControlV1);
const commandsClient = windowServices.get(commandsV1);

const VOLUME_STEP = 5;

async function stepSystemVolume(delta: number) {
  const levels = await systemControlClient.levels();
  if (levels.volume === null) return;
  const next = Math.max(0, Math.min(100, Math.round(levels.volume + delta)));
  await systemControlClient.setVolume({ level: next });
}

type UseCollapsedBarGesturesOptions = {
  barRef: RefObject<HTMLDivElement | null>;
  active: boolean;
  homePage: IslandPage;
  onOpenPage: (page: IslandPage) => void;
};

export function useCollapsedBarGestures({
  barRef,
  active,
  homePage,
  onOpenPage,
}: UseCollapsedBarGesturesOptions) {
  const { bindings } = useCollapsedGestures();
  const latestRef = useRef({ active, bindings, homePage, onOpenPage });
  latestRef.current = { active, bindings, homePage, onOpenPage };

  const executor = useMemo<CollapsedGestureExecutor>(() => ({
    toggleExpand: () => {
      latestRef.current.onOpenPage(latestRef.current.homePage);
    },
    mediaPlayPause: async () => {
      await mediaClient.playPause();
    },
    mediaPrevious: async () => {
      await mediaClient.previous();
    },
    mediaNext: async () => {
      await mediaClient.next();
    },
    openSearch: async () => {
      await searchClient.open({});
    },
    screenshot: () => {
      runIslandAction("screenshot.start");
    },
    volumeUp: () => stepSystemVolume(VOLUME_STEP),
    volumeDown: () => stepSystemVolume(-VOLUME_STEP),
    runPluginCommand: async (plugin, command) => {
      await commandsClient.run({ plugin, command });
    },
  }), []);

  const run = useCallback((binding: CollapsedGestureBinding) => {
    void dispatchCollapsedGesture(binding, executor).catch((error: unknown) => {
      console.error("Failed to execute collapsed bar gesture", error);
    });
  }, [executor]);

  const onDoubleClick = useCallback((event: MouseEvent<HTMLElement>) => {
    const current = latestRef.current;
    if (!current.active || current.bindings.doubleClick === "none") return;
    event.preventDefault();
    event.stopPropagation();
    run(current.bindings.doubleClick);
  }, [run]);

  const onMouseDown = useCallback((event: MouseEvent<HTMLElement>) => {
    const current = latestRef.current;
    if (!current.active || event.button !== 1 || current.bindings.middleClick === "none") return;
    event.preventDefault();
  }, []);

  const onAuxClick = useCallback((event: MouseEvent<HTMLElement>) => {
    const current = latestRef.current;
    if (!current.active || event.button !== 1 || current.bindings.middleClick === "none") return;
    event.preventDefault();
    event.stopPropagation();
    run(current.bindings.middleClick);
  }, [run]);

  const wheelActive = active && (bindings.wheelUp !== "none" || bindings.wheelDown !== "none");

  useEffect(() => {
    const element = barRef.current;
    if (!wheelActive || !element) return;
    const throttle = createWheelGestureThrottle();
    const onWheel = (event: WheelEvent) => {
      const current = latestRef.current;
      if (!current.active || event.deltaY === 0) return;
      const targetSlot = event.deltaY < 0 ? "wheelUp" : "wheelDown";
      const binding = current.bindings[targetSlot];
      if (binding === "none") return;
      event.preventDefault();
      event.stopPropagation();
      const direction = throttle.consume(event.deltaY, performance.now());
      if (direction === null) return;
      run(current.bindings[direction]);
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      throttle.reset();
      element.removeEventListener("wheel", onWheel);
    };
  }, [barRef, run, wheelActive]);

  return { onDoubleClick, onMouseDown, onAuxClick };
}
