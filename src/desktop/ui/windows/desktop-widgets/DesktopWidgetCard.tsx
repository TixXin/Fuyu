import { CopyPlus, GripHorizontal, Lock, Maximize2, Monitor, SlidersHorizontal, Unlock, X } from "lucide-react";
import type { CSSProperties, MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from "react";
import { Spinner } from "@fuyu/plugin-base/client/ui";
import type { DesktopResizeDirection } from "../../features/desktop-widgets/layout";
import type { DesktopWidgetAppearance, DesktopWidgetItem, DesktopWidgetMaterial, DesktopWidgetSize } from "../../features/desktop-widgets/types";
import type { DesktopWidgetChrome, DesktopWidgetSlotMeta, DesktopWidgetSlotProps } from "../../features/plugin-kernel/slots";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useLocale, useTranslation } from "../../i18n";
import { localizedTitle } from "../../features/plugin-kernel/slotTitle";
import { hexToRgba } from "../../lib/settings/settings";
import type { Wallpapers } from "../../lib/settings/api";
import type { ImageSize, ScreenRect } from "../../lib/theme/wallpaperSlice";
import { widgetSlot } from "../island/slots/widget";
import { desktopIslandWidgetSlot, desktopWidgetSlot } from "./desktopWidgetSlot";
import { DesktopWidgetBackdrop } from "./DesktopWidgetBackdrop";
import { DesktopWidgetAppearancePopover, hasDesktopWidgetConfigSchema } from "./DesktopWidgetAppearancePopover";
import { resolveEffectiveDesktopMaterial } from "./configSchemaFields";
import { DesktopWidgetResizeHandles } from "./DesktopWidgetResizeHandles";

const CARD_PADDING_X = 14;
const CARD_PADDING_Y = 12;
const EXTERNAL_BAR_TOP_THRESHOLD = 28;

type CardEntry = {
  slot: "desktop" | "desktop-island" | "island";
  id: string;
  name: string;
  sizes: DesktopWidgetSize[];
  desktopMeta?: DesktopWidgetSlotMeta;
};

type DesktopWidgetCardProps = {
  item: DesktopWidgetItem;
  entry: CardEntry | null;
  waking?: boolean;
  renderSize: DesktopWidgetSize;
  x: number;
  y: number;
  width: number;
  height: number;
  dx: number;
  dy: number;
  dragging: boolean;
  resizing: boolean;
  locked: boolean;
  visible: boolean;
  reducedMotion: boolean;
  powerMode: "normal" | "saver";
  globalOpacity: number;
  baseBgHex: string;
  canMoveMonitor: boolean;
  popoverOpen: boolean;
  wallpapers: Wallpapers | null;
  wallpaperSizes: ReadonlyMap<string, ImageSize>;
  monitorOrigin: { x: number; y: number };
  setCardNode: (node: HTMLDivElement | null) => void;
  onCardClickCapture: (event: ReactMouseEvent<HTMLDivElement>) => void;
  onBeginDrag: (event: ReactPointerEvent<HTMLElement>) => void;
  onMoveDrag: (event: ReactPointerEvent<HTMLElement>) => void;
  onEndDrag: (commit: boolean, event?: ReactPointerEvent<HTMLElement>) => void;
  onBeginResize: (dir: DesktopResizeDirection) => (event: ReactPointerEvent<HTMLElement>) => void;
  onMoveResize: (event: ReactPointerEvent<HTMLElement>) => void;
  onEndResize: (commit: boolean) => void;
  onHoverChange: (hovered: boolean) => void;
  onCycleSize: () => void;
  onToggleLock: () => void;
  onDuplicate: () => void;
  onRemove: () => void;
  onMoveMonitor: () => void;
  onTogglePopover: () => void;
  onPatchAppearance: (patch: Partial<DesktopWidgetAppearance>) => void;
  onPatchConfig: (patch: Record<string, unknown>) => void;
  requestBounds: DesktopWidgetSlotProps["requestBounds"];
};

function defaultMaterialFor(meta?: DesktopWidgetSlotMeta): DesktopWidgetMaterial {
  if (meta?.defaultChrome === "frameless") return "frameless";
  if (meta?.defaultChrome === "glass") return "liquid-glass";
  return "solid";
}

function materialToChrome(material: DesktopWidgetMaterial): DesktopWidgetChrome {
  if (material === "frameless") return "frameless";
  if (material === "liquid-glass") return "glass";
  return "card";
}

export function DesktopWidgetCard({
  item,
  entry,
  waking = false,
  renderSize,
  x,
  y,
  width,
  height,
  dx,
  dy,
  dragging,
  resizing,
  locked,
  visible,
  reducedMotion,
  powerMode,
  globalOpacity,
  baseBgHex,
  canMoveMonitor,
  popoverOpen,
  wallpapers,
  wallpaperSizes,
  monitorOrigin,
  setCardNode,
  onCardClickCapture,
  onBeginDrag,
  onMoveDrag,
  onEndDrag,
  onBeginResize,
  onMoveResize,
  onEndResize,
  onHoverChange,
  onCycleSize,
  onToggleLock,
  onDuplicate,
  onRemove,
  onMoveMonitor,
  onTogglePopover,
  onPatchAppearance,
  onPatchConfig,
  requestBounds,
}: DesktopWidgetCardProps) {
  const { locale } = useLocale();
  const copy = useTranslation().desktopWidgets.canvas;
  const widgetId = entry?.id ?? item.widgetId ?? item.id;
  const name = entry?.name ?? localizedTitle(entry?.desktopMeta?.label, locale) ?? widgetId;
  const defaultMaterial = defaultMaterialFor(entry?.desktopMeta);
  const chromeLocked = Boolean(entry?.desktopMeta?.lockChrome && entry.desktopMeta.defaultChrome === "frameless");
  const allowCustomBackdrop = entry?.desktopMeta?.allowCustomBackdrop !== false;
  const material = resolveEffectiveDesktopMaterial({
    itemMaterial: item.appearance?.material,
    defaultMaterial,
    chromeLocked,
    allowCustomBackdrop,
  });
  const opacity = item.appearance?.opacity ?? globalOpacity;
  const frameless = material === "frameless";
  const canResize = !locked && (entry?.sizes.length ?? 0) > 1;
  const allowFreeResize = !locked && (entry?.slot !== "desktop" || entry.desktopMeta?.resizable !== undefined);
  const allowDuplicate = !locked && entry?.desktopMeta?.multipleInstances !== false;
  const hasConfig = hasDesktopWidgetConfigSchema(entry?.desktopMeta?.configSchema);
  const showAppearanceBtn = !locked && (!chromeLocked || hasConfig);
  const showBar = !(locked && chromeLocked);
  const externalBar = showBar && chromeLocked && !locked && y >= EXTERNAL_BAR_TOP_THRESHOLD;
  const paddingX = frameless ? 0 : CARD_PADDING_X;
  const paddingY = frameless ? 0 : CARD_PADDING_Y;
  const contentWidth = frameless ? width : Math.max(64, width - paddingX * 2);
  const contentHeight = frameless ? height : Math.max(48, height - paddingY * 2);
  const cardScreenRect: ScreenRect = {
    x: monitorOrigin.x + x + dx,
    y: monitorOrigin.y + y + dy,
    width,
    height,
  };

  const cardStyle = {
    left: x,
    top: y,
    width,
    height,
    "--desktop-card-bg": frameless
      ? "transparent"
      : hexToRgba(baseBgHex, (material === "liquid-glass" ? Math.min(opacity, 56) : opacity) / 100),
    ...(dragging ? { transform: `translate(${dx}px, ${dy}px)` } : {}),
  } as CSSProperties;

  const islandSize = renderSize === "xl" ? "l" : renderSize;

  const handleBodyPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (locked || event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    const handle = target?.closest("[data-fuyu-drag-handle]");
    if (!handle) return;
    const interactive = target?.closest("button, a, input, textarea, select");
    if (interactive && interactive !== handle && handle.contains(interactive)) return;
    onBeginDrag(event);
  };

  return (
    <div
      ref={setCardNode}
      className={`desktop-widget-card desktop-widget-card--${material}`}
      style={cardStyle}
      data-widget={widgetId}
      data-instance={item.id}
      data-size={renderSize}
      data-material={material}
      data-chrome-locked={chromeLocked ? "true" : undefined}
      data-dragging={dragging || resizing ? true : undefined}
      onClickCapture={onCardClickCapture}
      onPointerEnter={externalBar ? () => onHoverChange(true) : undefined}
      onPointerLeave={externalBar ? () => onHoverChange(false) : undefined}
    >
      {allowCustomBackdrop ? (
        <DesktopWidgetBackdrop
          material={material}
          appearance={item.appearance}
          visible={visible}
          reducedMotion={reducedMotion}
          cardRect={cardScreenRect}
          wallpapers={wallpapers}
          wallpaperSizes={wallpaperSizes}
        />
      ) : null}
      {showBar && (
        <div className={`desktop-widget-card__bar${externalBar ? " desktop-widget-card__bar--external" : ""}`}>
          {!locked && (
            <button
              type="button"
              className="desktop-widget-card__drag"
              aria-label={copy.dragAria(name)}
              title={copy.dragAria(name)}
              onPointerDown={onBeginDrag}
              onPointerMove={onMoveDrag}
              onPointerUp={(event) => onEndDrag(true, event)}
              onPointerCancel={() => onEndDrag(false)}
            >
              <GripHorizontal size={13} strokeWidth={2.2} aria-hidden="true" />
            </button>
          )}
          <div className="desktop-widget-card__actions">
            {showAppearanceBtn && (
              <button
                type="button"
                className="desktop-widget-card__btn"
                data-action="appearance"
                aria-label={copy.appearanceAria(name)}
                title={copy.appearanceAria(name)}
                aria-expanded={popoverOpen}
                onClick={(event) => {
                  event.stopPropagation();
                  onTogglePopover();
                }}
              >
                <SlidersHorizontal size={11} strokeWidth={2.2} aria-hidden="true" />
              </button>
            )}
            {allowDuplicate && (
              <button
                type="button"
                className="desktop-widget-card__btn"
                data-action="duplicate"
                aria-label={copy.duplicateAria(name)}
                title={copy.duplicateAria(name)}
                onClick={onDuplicate}
              >
                <CopyPlus size={11} strokeWidth={2.2} aria-hidden="true" />
              </button>
            )}
            {canResize && (
              <button
                type="button"
                className="desktop-widget-card__btn"
                data-action="resize"
                aria-label={copy.resizeAria(name)}
                title={copy.resizeAria(name)}
                onClick={onCycleSize}
              >
                <Maximize2 size={11} strokeWidth={2.2} aria-hidden="true" />
              </button>
            )}
            {canMoveMonitor && (
              <button
                type="button"
                className="desktop-widget-card__btn"
                data-action="move-monitor"
                aria-label={copy.moveMonitorAria(name)}
                title={copy.moveMonitorAria(name)}
                onClick={onMoveMonitor}
              >
                <Monitor size={11} strokeWidth={2.2} aria-hidden="true" />
              </button>
            )}
            <button
              type="button"
              className="desktop-widget-card__btn"
              data-action="lock"
              aria-label={locked ? copy.unlockAria : copy.lockAria}
              title={locked ? copy.unlockAria : copy.lockAria}
              onClick={onToggleLock}
            >
              {locked ? (
                <Lock size={11} strokeWidth={2.2} aria-hidden="true" />
              ) : (
                <Unlock size={11} strokeWidth={2.2} aria-hidden="true" />
              )}
            </button>
            {!locked && (
              <button
                type="button"
                className="desktop-widget-card__btn"
                data-action="remove"
                aria-label={copy.removeAria(name)}
                title={copy.removeAria(name)}
                onClick={onRemove}
              >
                <X size={11} strokeWidth={2.4} aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      )}
      <div
        className="desktop-widget-card__body"
        onPointerDown={handleBodyPointerDown}
        onPointerMove={onMoveDrag}
        onPointerUp={(event) => onEndDrag(true, event)}
        onPointerCancel={() => onEndDrag(false)}
      >
        {entry ? (
          entry.slot === "desktop" ? (
            <SlotView
              slot={desktopWidgetSlot}
              props={{
                instanceId: item.id,
                size: renderSize,
                width: contentWidth,
                height: contentHeight,
                surface: "desktop",
                visible,
                reducedMotion,
                powerMode,
                chrome: materialToChrome(material),
                config: item.config ?? {},
                updateConfig: onPatchConfig,
                x,
                y,
                locked,
                requestBounds,
              }}
              select={(items) => items.filter((candidate) => candidate.id === widgetId).slice(0, 1)}
            />
          ) : (
            <SlotView
              slot={entry.slot === "desktop-island" ? desktopIslandWidgetSlot : widgetSlot}
              props={{
                size: islandSize,
                width: contentWidth,
                height: contentHeight,
                surface: "desktop",
                visible,
                reducedMotion,
                powerMode,
              }}
              select={(items) =>
                items.filter((candidate) => candidate.id === widgetId && candidate.sizes.includes(islandSize)).slice(0, 1)
              }
            />
          )
        ) : waking ? (
          <div className="desktop-widget-card__empty" data-waking="true">
            <Spinner size="sm" />
          </div>
        ) : (
          <div className="desktop-widget-card__empty">
            <span className="desktop-widget-card__empty-title">{copy.unavailableWidget(name)}</span>
            {widgetId === "weather" && (
              <span className="desktop-widget-card__empty-hint">{copy.weatherUnavailableHint}</span>
            )}
          </div>
        )}
      </div>
      {allowFreeResize && (
        <DesktopWidgetResizeHandles
          ariaLabel={copy.resizeHandleAria(name)}
          onBeginResize={onBeginResize}
          onMoveResize={onMoveResize}
          onEndResize={onEndResize}
        />
      )}
      {popoverOpen && showAppearanceBtn && (
        <DesktopWidgetAppearancePopover
          item={item}
          globalOpacity={globalOpacity}
          defaultMaterial={defaultMaterial}
          chromeLocked={chromeLocked}
          allowCustomBackdrop={allowCustomBackdrop}
          configSchema={entry?.desktopMeta?.configSchema}
          onPatchAppearance={onPatchAppearance}
          onPatchConfig={onPatchConfig}
          onClose={onTogglePopover}
        />
      )}
    </div>
  );
}
