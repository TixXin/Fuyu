import {
  CopyPlus,
  GripHorizontal,
  Lock,
  Maximize2,
  Monitor,
  SlidersHorizontal,
  Unlock,
  X,
} from "lucide-react";
import type { CSSProperties, MouseEvent as ReactMouseEvent, PointerEvent as ReactPointerEvent } from "react";
import type {
  DesktopWidgetAppearance,
  DesktopWidgetItem,
  DesktopWidgetMaterial,
  DesktopWidgetSize,
} from "../../features/desktop-widgets/types";
import type { DesktopWidgetChrome, DesktopWidgetSlotMeta } from "../../features/plugin-kernel/slots";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useLocale, useTranslation } from "../../i18n";
import { localizedTitle } from "../../features/plugin-kernel/slotTitle";
import { hexToRgba } from "../../lib/settings/settings";
import type { Wallpapers } from "../../lib/settings/api";
import type { ImageSize, ScreenRect } from "../../lib/theme/wallpaperSlice";
import { widgetSlot } from "../island/slots/widget";
import { desktopWidgetSlot } from "./desktopWidgetSlot";
import { DesktopWidgetBackdrop } from "./DesktopWidgetBackdrop";
import { DesktopWidgetAppearancePopover } from "./DesktopWidgetAppearancePopover";

const CARD_PADDING_X = 14;
const CARD_PADDING_Y = 12;

type CardEntry = {
  slot: "desktop" | "island";
  id: string;
  name: string;
  sizes: DesktopWidgetSize[];
  desktopMeta?: DesktopWidgetSlotMeta;
};

type DesktopWidgetCardProps = {
  item: DesktopWidgetItem;
  entry: CardEntry | null;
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
  onEndDrag: (commit: boolean) => void;
  onBeginResize: (event: ReactPointerEvent<HTMLElement>) => void;
  onMoveResize: (event: ReactPointerEvent<HTMLElement>) => void;
  onEndResize: (commit: boolean) => void;
  onCycleSize: () => void;
  onToggleLock: () => void;
  onDuplicate: () => void;
  onRemove: () => void;
  onMoveMonitor: () => void;
  onTogglePopover: () => void;
  onPatchAppearance: (patch: Partial<DesktopWidgetAppearance>) => void;
  onPatchConfig: (patch: Record<string, unknown>) => void;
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
  onCycleSize,
  onToggleLock,
  onDuplicate,
  onRemove,
  onMoveMonitor,
  onTogglePopover,
  onPatchAppearance,
  onPatchConfig,
}: DesktopWidgetCardProps) {
  const { locale } = useLocale();
  const copy = useTranslation().desktopWidgets.canvas;
  const widgetId = entry?.id ?? item.widgetId ?? item.id;
  const name = entry?.name ?? localizedTitle(entry?.desktopMeta?.label, locale) ?? widgetId;
  const material: DesktopWidgetMaterial = item.appearance?.material ?? defaultMaterialFor(entry?.desktopMeta);
  const opacity = item.appearance?.opacity ?? globalOpacity;
  const frameless = material === "frameless";
  const canResize = !locked && (entry?.sizes.length ?? 0) > 1;
  const allowFreeResize = !locked && (entry?.slot !== "desktop" || entry.desktopMeta?.resizable !== undefined);
  const allowDuplicate = !locked && entry?.desktopMeta?.multipleInstances !== false;
  const paddingX = frameless ? 4 : CARD_PADDING_X;
  const paddingY = frameless ? 4 : CARD_PADDING_Y;
  const contentWidth = Math.max(64, width - paddingX * 2);
  const contentHeight = Math.max(48, height - paddingY * 2);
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

  return (
    <div
      ref={setCardNode}
      className={`desktop-widget-card desktop-widget-card--${material}`}
      style={cardStyle}
      data-widget={widgetId}
      data-instance={item.id}
      data-size={renderSize}
      data-material={material}
      data-dragging={dragging || resizing ? true : undefined}
      onClickCapture={onCardClickCapture}
    >
      <DesktopWidgetBackdrop
        material={material}
        appearance={item.appearance}
        visible={visible}
        reducedMotion={reducedMotion}
        cardRect={cardScreenRect}
        wallpapers={wallpapers}
        wallpaperSizes={wallpaperSizes}
      />
      <div className="desktop-widget-card__bar">
        {!locked && (
          <button
            type="button"
            className="desktop-widget-card__drag"
            aria-label={copy.dragAria(name)}
            title={copy.dragAria(name)}
            onPointerDown={onBeginDrag}
            onPointerMove={onMoveDrag}
            onPointerUp={() => onEndDrag(true)}
            onPointerCancel={() => onEndDrag(false)}
          >
            <GripHorizontal size={13} strokeWidth={2.2} aria-hidden="true" />
          </button>
        )}
        <div className="desktop-widget-card__actions">
          {!locked && (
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
      <div className="desktop-widget-card__body">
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
              }}
              select={(items) => items.filter((candidate) => candidate.id === widgetId).slice(0, 1)}
            />
          ) : (
            <SlotView
              slot={widgetSlot}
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
        <div
          className="desktop-widget-card__resize"
          role="separator"
          aria-label={copy.resizeHandleAria(name)}
          onPointerDown={onBeginResize}
          onPointerMove={onMoveResize}
          onPointerUp={() => onEndResize(true)}
          onPointerCancel={() => onEndResize(false)}
        />
      )}
      {popoverOpen && (
        <DesktopWidgetAppearancePopover
          item={item}
          globalOpacity={globalOpacity}
          configSchema={entry?.desktopMeta?.configSchema}
          onPatchAppearance={onPatchAppearance}
          onPatchConfig={onPatchConfig}
          onClose={onTogglePopover}
        />
      )}
    </div>
  );
}
