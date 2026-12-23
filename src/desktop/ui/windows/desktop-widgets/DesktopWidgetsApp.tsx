import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent as ReactMouseEvent } from "react";
import { setPanelAwake } from "../../components/island-widget/panelAwake";
import {
  closeWidgetPluginWindows, listDesktopWidgetMonitors, listenDesktopWidgetsMonitors,
  listenDesktopWidgetsVisibility, openDesktopWidgetIslandPage, setDesktopWidgetRects,
} from "./api";
import type { CanvasFrame } from "./canvasFrame";
import { resolveCrossMonitorDrop, type DesktopCursorTarget } from "./dragCoords";
import {
  addDesktopWidgetInstance, clampDesktopWidgetPosition, cycleDesktopWidgetSize, desktopWidgetDimensions, moveDesktopWidgetToMonitor,
  removeDesktopWidgetInstance, restoreDesktopWidgetInstance, updateDesktopWidgetAppearance, updateDesktopWidgetConfig, widgetIdOf,
} from "../../features/desktop-widgets/layout";
import { isOnHomeMonitor, monitorKeyForCopy, nextMonitorKey, resolveWidgetMonitorKey, widgetsForMonitor } from "../../features/desktop-widgets/monitors";
import { useDesktopWidgetsSettings } from "../../features/desktop-widgets/storage";
import type { DesktopMonitorInfo, DesktopWidgetRect, DesktopWidgetSize } from "../../features/desktop-widgets/types";
import type { DesktopWidgetSlotProps } from "../../features/plugin-kernel/slots";
import { localizedTitle } from "../../features/plugin-kernel/slotTitle";
import { useLocale } from "../../i18n";
import { hexToRgba } from "../../lib/settings/settings";
import { useIslandSettings } from "../../lib/settings/useIslandSettings";
import { accentVariables, inkVariables, surfaceThemeColors } from "../../lib/theme/themeMode";
import { useAccentColor } from "../../lib/theme/useAccentColor";
import { useWindowSkin } from "../../lib/theme/useWindowSkin";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useResolvedTheme } from "../../lib/theme/useResolvedTheme";
import { isLightIsland } from "../../utils/color";
import { useIslandWidgets } from "../island/custom-panels/useIslandWidgets";
import { ensureDesktopBuiltins } from "../island/slots/desktopBuiltins";
import { DesktopArrangeOverlay } from "./DesktopArrangeOverlay";
import { DesktopWidgetCard } from "./DesktopWidgetCard";
import { DesktopWidgetRemovedToast, type RemovedWidgetNotice } from "./DesktopWidgetRemovedToast";
import { DesktopWidgetsRunners } from "./DesktopWidgetsRunners";
import { canvasScreenOrigin } from "./glassBackdrop";
import { combineHitRects, measureOverlayHits, sameHitRects } from "./overlayHitRects";
import { useArrangePreview, useDesktopArrangement } from "./useDesktopArrangement";
import { useCanvasFramePlanner, useCanvasFrameState, useStageOriginSync } from "./useCanvasFrame";
import { useDesktopCardTransform } from "./useDesktopCardTransform";
import { useDesktopPluginRuntime } from "./useDesktopPluginRuntime";
import { useDesktopWidgetBounds } from "./useDesktopWidgetBounds";
import { useMissingWidgetName } from "./useMissingWidgetName";
import { useOverlayHitRects } from "./useOverlayHitRects";
import { useDesktopWallpapers } from "./useDesktopWallpapers";
import { useDevicePixelRatio } from "./useDevicePixelRatio";
import "../../features/plugin-kernel/PluginSlot.css";
import "./DesktopWidgetsApp.css";
import "./DesktopWidgetPresets.css";

const rejectBounds: DesktopWidgetSlotProps["requestBounds"] = () => ({
  applied: false,
  reason: "overlap-rejected",
  rect: { x: 0, y: 0, width: 0, height: 0 },
});

function supportedDesktopSizes(sizes: readonly string[] | undefined): DesktopWidgetSize[] {
  if (!sizes) return [];
  return sizes.filter(
    (size): size is DesktopWidgetSize => size === "s" || size === "m" || size === "l" || size === "w" || size === "xl",
  );
}

function effectiveWidgetSize(requested: DesktopWidgetSize, available: readonly DesktopWidgetSize[]): DesktopWidgetSize {
  if (available.length === 0 || available.includes(requested)) return requested;
  return available[0];
}

export function DesktopWidgetsApp({ monitorKey: propMonitorKey }: { monitorKey?: string | null } = {}) {
  const { locale } = useLocale();
  const [storedSettings, setStoredSettings] = useIslandSettings();
  const islandSettings = useResolvedTheme(storedSettings);
  useWindowSkin(islandSettings);
  const accent = useAccentColor(islandSettings);
  const reducedMotion = useReducedMotion();
  const instantMotion = reducedMotion || islandSettings.islandMotion === "none";
  const panelLook = useMemo(() => surfaceThemeColors(islandSettings, "panel"), [islandSettings]);
  const isLight = isLightIsland(panelLook.islandBackgroundColor);
  const { settings, save } = useDesktopWidgetsSettings();
  const islandLibrary = useIslandWidgets();
  const missingName = useMissingWidgetName();
  const canvasMonitorKey = propMonitorKey !== undefined
    ? propMonitorKey
    : new URLSearchParams(window.location.search).get("monitor");
  const [monitors, setMonitors] = useState<DesktopMonitorInfo[]>([]);
  const [desktopVisible, setDesktopVisible] = useState(true);
  const { state: frameState, setState: setFrameState, viewport } = useCanvasFrameState();
  const [popoverId, setPopoverId] = useState<string | null>(null);
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [removedNotice, setRemovedNotice] = useState<RemovedWidgetNotice | null>(null);
  const dismissRemovedNotice = useCallback(() => setRemovedNotice(null), []);
  const cardRefs = useRef(new Map<string, HTMLDivElement>());
  const rootRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const pendingFrameRef = useRef<CanvasFrame | null>(null);
  const sentRects = useRef<DesktopWidgetRect[]>([]);
  const closePopover = useCallback(() => setPopoverId(null), []);

  useEffect(() => {
    let stop: (() => void) | null = null;
    let active = true;
    setPanelAwake(true);
    void listenDesktopWidgetsVisibility(({ visible }) => {
      if (!active) return;
      setDesktopVisible(visible);
      setPanelAwake(visible);
    })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => console.error("Failed to listen for desktop widgets visibility", error));
    return () => {
      active = false;
      stop?.();
      setPanelAwake(true);
    };
  }, []);

  useEffect(() => {
    let alive = true;
    let stop: (() => void) | null = null;
    void listDesktopWidgetMonitors().then((list) => { if (alive) setMonitors(list); }).catch(() => undefined);
    void listenDesktopWidgetsMonitors((list) => { if (alive) setMonitors(list); })
      .then((unlisten) => {
        if (alive) stop = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      stop?.();
    };
  }, []);

  const visibleWidgets = useMemo(
    () => widgetsForMonitor(settings, canvasMonitorKey, monitors),
    [canvasMonitorKey, monitors, settings],
  );
  const builtinWidgetIds = useMemo(
    () => new Set(islandLibrary.widgets.filter((widget) => !widget.plugin).map((widget) => widget.id)),
    [islandLibrary.widgets],
  );
  const { desktopSlotItems, desktopIslandItems, isWidgetWaking } = useDesktopPluginRuntime(visibleWidgets, builtinWidgetIds, save);

  const cards = useMemo(
    () =>
      visibleWidgets.map((item) => {
        const wid = widgetIdOf(item);
        const matchesOwner = (candidate: { owner?: string }) =>
          !item.pluginId || !candidate.owner || candidate.owner === item.pluginId;
        const desktopItem = desktopSlotItems.find((candidate) => candidate.id === wid && matchesOwner(candidate));
        const desktopIslandItem = desktopItem
          ? null
          : desktopIslandItems.find((candidate) => candidate.id === wid && matchesOwner(candidate));
        const candidateIsland = desktopItem || desktopIslandItem ? null : islandLibrary.find(wid);
        const islandEntry = candidateIsland && (
          !item.pluginId ||
          (item.pluginId === "desktop-widgets" && !candidateIsland.plugin) ||
          (candidateIsland.plugin && candidateIsland.group === item.pluginId)
        ) ? candidateIsland : null;
        const entry = desktopItem
          ? {
              slot: "desktop" as const,
              id: desktopItem.id,
              name: localizedTitle(desktopItem.label, locale) ?? desktopItem.id,
              sizes: supportedDesktopSizes(desktopItem.sizes ?? (desktopItem.defaultSize ? [desktopItem.defaultSize] : ["m"])),
              desktopMeta: desktopItem,
            }
          : desktopIslandItem
            ? {
                slot: "desktop-island" as const,
                id: desktopIslandItem.id,
                name: localizedTitle(desktopIslandItem.label, locale) ?? desktopIslandItem.id,
                sizes: supportedDesktopSizes(desktopIslandItem.sizes),
              }
            : islandEntry
              ? { slot: "island" as const, id: islandEntry.id, name: islandEntry.name, sizes: supportedDesktopSizes(islandEntry.sizes) }
              : null;
        const availableSizes = entry?.sizes ?? [];
        const renderSize = effectiveWidgetSize(item.size, availableSizes);
        const dims = desktopWidgetDimensions(renderSize, item);
        const pos = clampDesktopWidgetPosition(item.x, item.y, renderSize, viewport.width, viewport.height, dims);
        const anchored = isOnHomeMonitor(item, settings.monitorKey, canvasMonitorKey, monitors);
        const waking = entry === null && isWidgetWaking(item);
        return { id: item.id, item, wid, entry, availableSizes, renderSize, rect: { ...pos, ...dims }, anchored, waking };
      }),
    [canvasMonitorKey, desktopIslandItems, desktopSlotItems, isWidgetWaking, islandLibrary, locale, monitors, settings.monitorKey, viewport.height, viewport.width, visibleWidgets],
  );
  const { layout, arrange } = useDesktopArrangement(cards, viewport);
  const handleDropToMonitor = useCallback(
    (id: string, target: DesktopCursorTarget, grabOffset: { x: number; y: number }) => {
      save((prev) => {
        const item = prev.widgets.find((entry) => entry.id === id);
        if (!item) return prev;
        const dropped = resolveCrossMonitorDrop(target, grabOffset, item);
        return moveDesktopWidgetToMonitor(prev, id, dropped.monitorKey, monitors, { width: target.workWidth, height: target.workHeight }, dropped);
      });
    },
    [monitors, save],
  );
  const { drag, resize, beginDrag, moveDrag, finishDrag, beginResize, moveResize, finishResize } = useDesktopCardTransform({
    locked: settings.locked, viewport, save, onStart: closePopover, arrange, stageRef,
    canvasMonitorKey, canCrossMonitor: monitors.length > 1, onDropToMonitor: handleDropToMonitor,
  });
  const arrangePreview = useArrangePreview(drag, resize, arrange, viewport);
  const boundsFns = useDesktopWidgetBounds({ cards, layout, locked: settings.locked, viewport, save });
  useStageOriginSync(stageRef, pendingFrameRef);
  const layoutRects = useMemo(() => [...layout.values()], [layout]);
  useCanvasFramePlanner({ state: frameState, setState: setFrameState, rects: layoutRects, expanded: Boolean(drag || resize || popoverId || removedNotice), pendingFrameRef });

  const needsWallpaper = useMemo(
    () => visibleWidgets.some((item) => item.appearance?.material === "liquid-glass"),
    [visibleWidgets],
  );
  const { wallpapers, sizes: wallpaperSizes } = useDesktopWallpapers(needsWallpaper);
  const screenScale = useDevicePixelRatio();
  const screenOrigin = useMemo(() => canvasScreenOrigin(frameState, canvasMonitorKey, screenScale), [canvasMonitorKey, frameState, screenScale]);
  const powerMode = islandSettings.powerMode === "saver" ? "saver" : "normal";

  const reportRects = useCallback((onlyIfChanged = false) => {
    const rects: DesktopWidgetRect[] = [];
    for (const [id, node] of cardRefs.current.entries()) {
      const box = node.getBoundingClientRect();
      if (box.width > 0 && box.height > 0) {
        rects.push({ x: box.left, y: box.top, width: box.width, height: box.height });
      }
      if (id === hoveredId || id === popoverId || drag?.id === id) {
        const bar = node.querySelector<HTMLElement>(":scope > .desktop-widget-card__bar");
        if (bar) {
          const barBox = bar.getBoundingClientRect();
          if (barBox.width > 0 && barBox.height > 0) {
            rects.push({ x: barBox.left, y: barBox.top, width: barBox.width, height: barBox.height });
          }
        }
      }
    }
    const view = { width: window.innerWidth, height: window.innerHeight };
    const hits = rootRef.current ? measureOverlayHits(rootRef.current, view) : { rects: [], capture: false };
    const next = combineHitRects(rects, hits, view);
    if (onlyIfChanged && sameHitRects(next, sentRects.current)) return;
    sentRects.current = next;
    void setDesktopWidgetRects(next).catch(() => undefined);
  }, [drag?.id, hoveredId, popoverId]);

  useLayoutEffect(() => {
    reportRects();
    const frame = window.requestAnimationFrame(() => reportRects());
    return () => window.cancelAnimationFrame(frame);
  }, [drag, frameState, hoveredId, layout, popoverId, reportRects, resize, visibleWidgets, viewport]);

  useOverlayHitRects(rootRef, useCallback(() => reportRects(true), [reportRects]));

  const handleCardClickCapture = useCallback((event: ReactMouseEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement | null;
    const trigger = target?.closest<HTMLElement>("[data-open-island-page]");
    const page = trigger?.dataset.openIslandPage;
    if (page) {
      event.preventDefault();
      event.stopPropagation();
      void openDesktopWidgetIslandPage(page).catch(() => undefined);
    }
  }, []);

  const runnerWidgetIds = useMemo(() => visibleWidgets.map((item) => widgetIdOf(item)), [visibleWidgets]);
  useEffect(() => {
    if (runnerWidgetIds.length > 0) void ensureDesktopBuiltins(runnerWidgetIds);
  }, [runnerWidgetIds]);

  const rootStyle = useMemo(
    () =>
      ({
        ...inkVariables(panelLook),
        ...accentVariables(accent),
        "--desktop-card-bg": hexToRgba(panelLook.islandBackgroundColor, settings.opacity / 100),
        "--desktop-bar-bg": hexToRgba(panelLook.islandBackgroundColor, 0.88),
      }) as CSSProperties,
    [accent, panelLook, settings.opacity],
  );

  const setCardNode = useCallback(
    (id: string) => (node: HTMLDivElement | null) => {
      if (node) cardRefs.current.set(id, node);
      else cardRefs.current.delete(id);
    },
    [],
  );

  return (
    <div
      ref={rootRef}
      data-fuyu-overlay-root=""
      className={`desktop-widgets-root stage--font-${islandSettings.fontFamily}${isLight ? " island-light" : ""}`}
      data-locked={settings.locked || undefined}
      data-motion={instantMotion ? "none" : "on"}
      data-desktop-paused={desktopVisible ? undefined : "true"}
      style={rootStyle}
      onClick={() => setPopoverId(null)}
    >
      <DesktopWidgetsRunners
        widgetIds={runnerWidgetIds}
        isLight={isLight}
        accent={accent}
        settings={islandSettings}
        setSettings={setStoredSettings}
        covered={!desktopVisible}
      />
      <div
        ref={stageRef}
        className="desktop-widgets-stage"
        style={{ left: -frameState.x, top: -frameState.y, width: viewport.width, height: viewport.height }}
      >
      <DesktopArrangeOverlay preview={arrangePreview} />
      {cards.map(({ item, wid, entry, availableSizes, renderSize, rect: baseRect, waking }) => {
        const resizing = resize?.id === item.id ? resize : null;
        const rect = layout.get(item.id) ?? baseRect;
        const dims = resizing ? { width: resizing.width, height: resizing.height } : { width: rect.width, height: rect.height };
        const cardX = resizing ? resizing.x : rect.x;
        const cardY = resizing ? resizing.y : rect.y;
        const moving = drag?.id === item.id ? drag : null;
        const effectiveMonitor = resolveWidgetMonitorKey(item, settings.monitorKey, monitors);
        const canMoveMonitor = !settings.locked && monitors.length > 1;

        return (
          <DesktopWidgetCard
            key={item.id}
            item={item}
            entry={entry}
            waking={waking}
            renderSize={renderSize}
            x={cardX}
            y={cardY}
            width={dims.width}
            height={dims.height}
            dx={moving?.dx ?? 0}
            dy={moving?.dy ?? 0}
            dragging={Boolean(moving)}
            resizing={Boolean(resizing)}
            locked={settings.locked}
            visible={desktopVisible}
            reducedMotion={instantMotion}
            powerMode={powerMode}
            globalOpacity={settings.opacity}
            baseBgHex={panelLook.islandBackgroundColor}
            inkColor={panelLook.inkColor}
            canMoveMonitor={canMoveMonitor}
            missingName={missingName(item)}
            popoverOpen={popoverId === item.id}
            wallpapers={wallpapers}
            wallpaperSizes={wallpaperSizes}
            screenOrigin={screenOrigin}
            screenScale={screenScale}
            setCardNode={setCardNode(item.id)}
            onCardClickCapture={handleCardClickCapture}
            onBeginDrag={beginDrag(item, rect)}
            onMoveDrag={moveDrag}
            onEndDrag={finishDrag}
            onBeginResize={beginResize(item, cardX, cardY, dims.width, dims.height, entry?.desktopMeta?.resizable)}
            onMoveResize={moveResize}
            onEndResize={finishResize}
            onHoverChange={(hovered) =>
              setHoveredId((current) => (hovered ? item.id : current === item.id ? null : current))
            }
            onCycleSize={() =>
              save((prev) => cycleDesktopWidgetSize(prev, item.id, availableSizes, viewport.width, viewport.height, monitors))
            }
            onToggleLock={() => save((prev) => ({ ...prev, locked: !prev.locked }))}
            onDuplicate={() =>
              save((prev) => addDesktopWidgetInstance(prev, wid, renderSize, viewport.width, viewport.height, item.pluginId, monitorKeyForCopy(item, prev.monitorKey, canvasMonitorKey), monitors))
            }
            onRemove={() => {
              if (popoverId === item.id) setPopoverId(null);
              void closeWidgetPluginWindows(item.id).catch(() => undefined);
              const index = settings.widgets.findIndex((widget) => widget.id === item.id);
              const removed = settings.widgets[index];
              const undo = () => removed && save((prev) => restoreDesktopWidgetInstance(prev, removed, index));
              setRemovedNotice((prev) => ({ id: (prev?.id ?? 0) + 1, name: entry?.name ?? missingName(item), undo }));
              save((prev) => removeDesktopWidgetInstance(prev, item.id));
            }}
            onMoveMonitor={() => {
              const target = nextMonitorKey(effectiveMonitor, monitors);
              if (target) save((prev) => moveDesktopWidgetToMonitor(prev, item.id, target, monitors));
            }}
            onTogglePopover={() => setPopoverId((current) => (current === item.id ? null : item.id))}
            onPatchAppearance={(patch) => save((prev) => updateDesktopWidgetAppearance(prev, item.id, patch))}
            onPatchConfig={(patch) => save((prev) => updateDesktopWidgetConfig(prev, item.id, patch))}
            requestBounds={boundsFns.get(item.id) ?? rejectBounds}
          />
        );
      })}
      </div>
      <DesktopWidgetRemovedToast notice={removedNotice} onDismiss={dismissRemovedNotice} />
    </div>
  );
}
