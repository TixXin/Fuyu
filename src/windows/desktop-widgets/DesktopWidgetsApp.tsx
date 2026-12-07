import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { GripHorizontal, Lock, Maximize2, Monitor, Unlock, X } from "lucide-react";
import { setPanelAwake } from "../../components/island-widget/panelAwake";
import {
  listDesktopWidgetMonitors,
  listenDesktopWidgetsMonitors,
  listenDesktopWidgetsVisibility,
  openDesktopWidgetIslandPage,
  setDesktopWidgetRects,
  setDesktopWidgetsInteractive,
} from "../../features/desktop-widgets/api";
import {
  clampDesktopWidgetPosition,
  cycleDesktopWidgetSize,
  desktopWidgetDimensions,
  nextMonitorKey,
  resolveWidgetMonitorKey,
  setDesktopWidgetMonitor,
  toggleDesktopWidget,
  updateDesktopWidgetPosition,
  widgetsForMonitor,
} from "../../features/desktop-widgets/layout";
import { useDesktopWidgetsSettings } from "../../features/desktop-widgets/storage";
import type {
  DesktopMonitorInfo,
  DesktopWidgetItem,
  DesktopWidgetRect,
  DesktopWidgetSize,
} from "../../features/desktop-widgets/types";
import { pluginRuntime } from "../../features/plugin-kernel/runtime";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useTranslation } from "../../i18n";
import { hexToRgba } from "../../lib/settings/settings";
import { useIslandSettings } from "../../lib/settings/useIslandSettings";
import { accentVariables, inkVariables, surfaceThemeColors } from "../../lib/theme/themeMode";
import { useAccentColor } from "../../lib/theme/useAccentColor";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import { useResolvedTheme } from "../../lib/theme/useResolvedTheme";
import { isLightIsland } from "../../utils/color";
import { useIslandWidgets } from "../island/custom-panels/useIslandWidgets";
import { widgetSlot } from "../island/slots/widget";
import "../island/slots/builtins";
import { DesktopWidgetsRunners } from "./DesktopWidgetsRunners";
import "../../features/plugin-kernel/PluginSlot.css";
import "./DesktopWidgetsApp.css";

const CARD_PADDING_X = 14;
const CARD_PADDING_Y = 12;

type DragState = {
  id: string;
  startClientX: number;
  startClientY: number;
  originX: number;
  originY: number;
  dx: number;
  dy: number;
};

function supportedDesktopSizes(sizes: readonly string[] | undefined): DesktopWidgetSize[] {
  if (!sizes) return [];
  return sizes.filter((size): size is DesktopWidgetSize => size === "s" || size === "m" || size === "l");
}

function effectiveWidgetSize(requested: DesktopWidgetSize, available: readonly DesktopWidgetSize[]): DesktopWidgetSize {
  if (available.length === 0 || available.includes(requested)) return requested;
  return available[0];
}

export function DesktopWidgetsApp({ monitorKey: propMonitorKey }: { monitorKey?: string | null } = {}) {
  const t = useTranslation();
  const copy = t.desktopWidgets.canvas;
  const [storedSettings, setStoredSettings] = useIslandSettings();
  const islandSettings = useResolvedTheme(storedSettings);
  const accent = useAccentColor(islandSettings);
  const reducedMotion = useReducedMotion();
  const instantMotion = reducedMotion || islandSettings.islandMotion === "none";
  const panelLook = useMemo(() => surfaceThemeColors(islandSettings, "panel"), [islandSettings]);
  const isLight = isLightIsland(panelLook.islandBackgroundColor);
  const { settings, save } = useDesktopWidgetsSettings();
  const library = useIslandWidgets();
  const canvasMonitorKey = propMonitorKey !== undefined
    ? propMonitorKey
    : new URLSearchParams(window.location.search).get("monitor");
  const [monitors, setMonitors] = useState<DesktopMonitorInfo[]>([]);

  const [viewport, setViewport] = useState(() => ({
    width: window.innerWidth || 1280,
    height: window.innerHeight || 800,
  }));
  const [drag, setDrag] = useState<DragState | null>(null);
  const cardRefs = useRef(new Map<string, HTMLDivElement>());

  useEffect(() => {
    void pluginRuntime("island");
  }, []);

  useEffect(() => {
    const onResize = () => {
      setViewport({ width: window.innerWidth || 1280, height: window.innerHeight || 800 });
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    let stop: (() => void) | null = null;
    let active = true;
    setPanelAwake(true);
    void listenDesktopWidgetsVisibility(({ visible }) => {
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

  const reportRects = useCallback(() => {
    const rects: DesktopWidgetRect[] = [];
    for (const node of cardRefs.current.values()) {
      const box = node.getBoundingClientRect();
      if (box.width > 0 && box.height > 0) {
        rects.push({ x: box.left, y: box.top, width: box.width, height: box.height });
      }
    }
    void setDesktopWidgetRects(rects).catch(() => undefined);
  }, []);

  useLayoutEffect(() => {
    reportRects();
    const frame = window.requestAnimationFrame(reportRects);
    return () => window.cancelAnimationFrame(frame);
  }, [drag, reportRects, visibleWidgets, viewport]);

  const beginDrag = useCallback(
    (item: DesktopWidgetItem) => (event: ReactPointerEvent<HTMLElement>) => {
      if (settings.locked || event.button !== 0) return;
      event.preventDefault();
      event.stopPropagation();
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        undefined;
      }
      const clamped = clampDesktopWidgetPosition(item.x, item.y, item.size, viewport.width, viewport.height);
      setDrag({
        id: item.id,
        startClientX: event.clientX,
        startClientY: event.clientY,
        originX: clamped.x,
        originY: clamped.y,
        dx: 0,
        dy: 0,
      });
      void setDesktopWidgetsInteractive(true).catch(() => undefined);
    },
    [settings.locked, viewport.height, viewport.width],
  );

  const moveDrag = useCallback((event: ReactPointerEvent<HTMLElement>) => {
    setDrag((current) => {
      if (!current) return null;
      return {
        ...current,
        dx: event.clientX - current.startClientX,
        dy: event.clientY - current.startClientY,
      };
    });
  }, []);

  const finishDrag = useCallback(
    (commit: boolean) => {
      setDrag((current) => {
        if (!current) return null;
        if (commit) {
          const targetX = current.originX + current.dx;
          const targetY = current.originY + current.dy;
          save((prev) => updateDesktopWidgetPosition(prev, current.id, targetX, targetY, viewport.width, viewport.height));
        }
        return null;
      });
      void setDesktopWidgetsInteractive(false).catch(() => undefined);
    },
    [save, viewport.height, viewport.width],
  );

  const handleCardClickCapture = useCallback((event: ReactMouseEvent<HTMLDivElement>) => {
    const target = event.target as HTMLElement | null;
    if (target?.closest(".todo-widget__add")) {
      event.preventDefault();
      event.stopPropagation();
      void openDesktopWidgetIslandPage("todo").catch(() => undefined);
    }
  }, []);

  const widgetIds = useMemo(() => visibleWidgets.map((item) => item.id), [visibleWidgets]);

  const rootStyle = useMemo(
    () =>
      ({
        ...inkVariables(panelLook),
        ...accentVariables(accent),
        "--desktop-card-bg": hexToRgba(panelLook.islandBackgroundColor, settings.opacity / 100),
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
      className={`desktop-widgets-root stage--font-${islandSettings.fontFamily}${isLight ? " island-light" : ""}`}
      data-locked={settings.locked || undefined}
      data-motion={instantMotion ? "none" : "on"}
      style={rootStyle}
    >
      <DesktopWidgetsRunners
        widgetIds={widgetIds}
        isLight={isLight}
        accent={accent}
        settings={islandSettings}
        setSettings={setStoredSettings}
      />
      {visibleWidgets.map((item) => {
        const entry = library.find(item.id);
        const availableSizes = supportedDesktopSizes(entry?.sizes);
        const renderSize = effectiveWidgetSize(item.size, availableSizes);
        const dims = desktopWidgetDimensions(renderSize);
        const clamped = clampDesktopWidgetPosition(item.x, item.y, renderSize, viewport.width, viewport.height);
        const moving = drag?.id === item.id ? drag : null;
        const name = entry?.name ?? item.id;
        const canResize = !settings.locked && availableSizes.length > 1;
        const effectiveMonitor = resolveWidgetMonitorKey(item, settings.monitorKey, monitors);
        const canMoveMonitor = !settings.locked && monitors.length > 1;
        const cardStyle: CSSProperties = {
          left: clamped.x,
          top: clamped.y,
          width: dims.width,
          height: dims.height,
          ...(moving ? { transform: `translate(${moving.dx}px, ${moving.dy}px)` } : {}),
        };

        return (
          <div
            key={item.id}
            ref={setCardNode(item.id)}
            className="desktop-widget-card"
            style={cardStyle}
            data-widget={item.id}
            data-size={renderSize}
            data-dragging={moving ? true : undefined}
            onClickCapture={handleCardClickCapture}
          >
            <div className="desktop-widget-card__bar">
              {!settings.locked && (
                <button
                  type="button"
                  className="desktop-widget-card__drag"
                  aria-label={copy.dragAria(name)}
                  title={copy.dragAria(name)}
                  onPointerDown={beginDrag(item)}
                  onPointerMove={moveDrag}
                  onPointerUp={() => finishDrag(true)}
                  onPointerCancel={() => finishDrag(false)}
                >
                  <GripHorizontal size={13} strokeWidth={2.2} aria-hidden="true" />
                </button>
              )}
              <div className="desktop-widget-card__actions">
                {canResize && (
                  <button
                    type="button"
                    className="desktop-widget-card__btn"
                    aria-label={copy.resizeAria(name)}
                    title={copy.resizeAria(name)}
                    onClick={() =>
                      save((prev) =>
                        cycleDesktopWidgetSize(prev, item.id, availableSizes, viewport.width, viewport.height),
                      )
                    }
                  >
                    <Maximize2 size={11} strokeWidth={2.2} aria-hidden="true" />
                  </button>
                )}
                <button
                  type="button"
                  className="desktop-widget-card__btn"
                  aria-label={settings.locked ? copy.unlockAria : copy.lockAria}
                  title={settings.locked ? copy.unlockAria : copy.lockAria}
                  onClick={() => save((prev) => ({ ...prev, locked: !prev.locked }))}
                >
                  {settings.locked ? (
                    <Lock size={11} strokeWidth={2.2} aria-hidden="true" />
                  ) : (
                    <Unlock size={11} strokeWidth={2.2} aria-hidden="true" />
                  )}
                </button>
                {!settings.locked && (
                  <button
                    type="button"
                    className="desktop-widget-card__btn"
                    aria-label={copy.removeAria(name)}
                    title={copy.removeAria(name)}
                    onClick={() => save((prev) => toggleDesktopWidget(prev, item.id, false))}
                  >
                    <X size={11} strokeWidth={2.4} aria-hidden="true" />
                  </button>
                )}
                {canMoveMonitor && (
                  <button
                    type="button"
                    className="desktop-widget-card__btn"
                    data-action="move-monitor"
                    aria-label={copy.moveMonitorAria(name)}
                    title={copy.moveMonitorAria(name)}
                    onClick={() => {
                      const target = nextMonitorKey(effectiveMonitor, monitors);
                      if (target) save((prev) => setDesktopWidgetMonitor(prev, item.id, target));
                    }}
                  >
                    <Monitor size={11} strokeWidth={2.2} aria-hidden="true" />
                  </button>
                )}
              </div>
            </div>
            <div className="desktop-widget-card__body">
              {entry ? (
                <SlotView
                  slot={widgetSlot}
                  props={{
                    size: renderSize,
                    width: dims.width - CARD_PADDING_X * 2,
                    height: dims.height - CARD_PADDING_Y * 2,
                  }}
                  select={(items) =>
                    items.filter((candidate) => candidate.id === item.id && candidate.sizes.includes(renderSize)).slice(0, 1)
                  }
                />
              ) : (
                <div className="desktop-widget-card__empty">
                  <span className="desktop-widget-card__empty-title">{copy.unavailableWidget(name)}</span>
                  {item.id === "weather" && (
                    <span className="desktop-widget-card__empty-hint">{copy.weatherUnavailableHint}</span>
                  )}
                </div>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}
