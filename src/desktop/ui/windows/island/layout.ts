import { clamp } from "../../utils/number.ts";
import { getCollapsedTextUnits } from "../../utils/text.ts";
import { maxIslandWidthFor, maxPanelHeightFor, maxPanelWidthFor, STAGE_WINDOW_WIDTH } from "../../lib/settings/panelRoom.ts";
import { AUTO_NOTCH_WING_MAX, MIN_COLLAPSED_FIXED_WIDTH, MIN_COLLAPSED_STRIP_PERCENT, MAX_COLLAPSED_STRIP_PERCENT } from "../../lib/settings/settingsLimits.ts";
import type { CollapsedWidthMode } from "../../lib/settings/types";

export const MIN_COLLAPSED_ISLAND_WIDTH = 280;
export const MIN_BARE_COLLAPSED_WIDTH = 72;
export const MAX_COLLAPSED_ISLAND_WIDTH = 340;
export const MIN_COLLAPSED_TEXT_UNITS = 2;
export const MAX_COLLAPSED_TEXT_UNITS = 12;
export const BASE_EXPANDED_ISLAND_HEIGHT = 306;
export const EXPANDED_ISLAND_WIDTH = 560;
export const POPUP_ISLAND_WIDTH = 400;

export function maxExpandedIslandWidth(scale: number, roomWidth?: number) {
  return Math.max(EXPANDED_ISLAND_WIDTH, maxPanelWidthFor(scale, roomWidth));
}

export function maxExpandedIslandHeight(scale: number, roomHeight?: number) {
  return maxPanelHeightFor(scale, roomHeight);
}

export const MAX_FITTED_COLLAPSED_WIDTH = 520;
export const MIN_COLLAPSED_ISLAND_HEIGHT = 28;
export const COLLAPSED_ISLAND_HEIGHT = 38;
export const MAX_GROWN_COLLAPSED_HEIGHT = 140;

export function grownCollapsedHeight(height: number, fallback = COLLAPSED_ISLAND_HEIGHT) {
  const base = Number.isFinite(fallback) ? clamp(Math.ceil(fallback), MIN_COLLAPSED_ISLAND_HEIGHT, MAX_GROWN_COLLAPSED_HEIGHT) : COLLAPSED_ISLAND_HEIGHT;
  return Number.isFinite(height) ? clamp(Math.ceil(height), MIN_COLLAPSED_ISLAND_HEIGHT, MAX_GROWN_COLLAPSED_HEIGHT) : base;
}

export function resolveCollapsedModeWidth({
  mode,
  fixedWidth,
  stripPercent,
  scale,
  roomWidth,
  cap,
}: {
  mode: CollapsedWidthMode;
  fixedWidth: number;
  stripPercent: number;
  scale: number;
  roomWidth?: number;
  cap: number;
}): number | null {
  if (mode === "auto") return null;
  if (mode === "fixed") {
    return Math.min(cap, Math.max(MIN_COLLAPSED_FIXED_WIDTH, Math.round(fixedWidth)));
  }
  const safeScale = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const pct = clamp(Math.round(stripPercent), MIN_COLLAPSED_STRIP_PERCENT, MAX_COLLAPSED_STRIP_PERCENT);
  const full = Math.floor((Math.max(roomWidth ?? STAGE_WINDOW_WIDTH, STAGE_WINDOW_WIDTH) - 4) / safeScale);
  const target = pct >= 99 ? full : Math.max(MIN_COLLAPSED_FIXED_WIDTH, Math.round(full * (pct / 100)));
  return Math.min(cap, target);
}

export type CollapsedRoom = { widthExtra?: number; onTaskbar?: boolean; roomWidth?: number };

export function maxCollapsedBarWidth(scale: number, { onTaskbar = false, roomWidth }: CollapsedRoom = {}) {
  return onTaskbar ? Math.min(MAX_FITTED_COLLAPSED_WIDTH, maxIslandWidthFor(scale, STAGE_WINDOW_WIDTH)) : maxIslandWidthFor(scale, roomWidth);
}

export function maxCollapsedIslandWidth(scale: number, room: CollapsedRoom = {}, mode: CollapsedWidthMode = "auto") {
  const maxBar = maxCollapsedBarWidth(scale, room);
  if (mode === "fixed" || mode === "strip") return maxBar;
  const reach = Math.max(MAX_FITTED_COLLAPSED_WIDTH, MAX_COLLAPSED_ISLAND_WIDTH + Math.round(room.widthExtra ?? 0));
  return Math.min(reach, maxBar);
}

export function maxCollapsedWidthExtra(scale: number, room: CollapsedRoom = {}) {
  return maxCollapsedBarWidth(scale, room) - MAX_COLLAPSED_ISLAND_WIDTH;
}

const DEFAULT_NOTCH_WIDTH = 240;

export type NotchWingRoom = { notchWidth?: number; roomWidth?: number };

export function maxNotchWingWidth(scale: number, { notchWidth = DEFAULT_NOTCH_WIDTH, roomWidth }: NotchWingRoom = {}) {
  const safeScale = typeof scale === "number" && Number.isFinite(scale) && scale > 0 ? scale : 1;
  const gap = Math.ceil(notchWidth / safeScale);
  const available = Math.floor((maxCollapsedBarWidth(safeScale, { roomWidth }) - gap) / 2);
  return Math.max(AUTO_NOTCH_WING_MAX, available);
}

export function panelIslandWidth(panelWidth: number, scale: number) {
  return Math.min(panelWidth, maxExpandedIslandWidth(scale));
}
export const POPUP_HEADER_SAVING = 58;
export const TODO_ROW_HEIGHT = 34;
export const TODO_GROW_START_ROWS = 2;
export function getCollapsedIslandWidth(text: string, extraWidth = 0, widthExtra = 0) {
  const visualUnits = getCollapsedTextUnits(text);
  const widthProgress =
    (clamp(
      visualUnits,
      MIN_COLLAPSED_TEXT_UNITS,
      MAX_COLLAPSED_TEXT_UNITS,
    ) -
      MIN_COLLAPSED_TEXT_UNITS) /
    (MAX_COLLAPSED_TEXT_UNITS - MIN_COLLAPSED_TEXT_UNITS);

  return Math.min(
    MAX_COLLAPSED_ISLAND_WIDTH,
    Math.round(
      MIN_COLLAPSED_ISLAND_WIDTH +
        widthProgress * (MAX_COLLAPSED_ISLAND_WIDTH - MIN_COLLAPSED_ISLAND_WIDTH) +
        Math.max(0, extraWidth),
    ),
  ) + Math.round(widthExtra);
}

const MAX_NOTICE_ISLAND_WIDTH = 460;
const NOTICE_UNIT_WIDTH = 13.5;

export function getNoticeIslandWidth(text: string, chromeWidth: number, widthExtra = 0) {
  const width = Math.round(getCollapsedTextUnits(text) * NOTICE_UNIT_WIDTH + Math.max(0, chromeWidth));
  return Math.min(MAX_NOTICE_ISLAND_WIDTH, Math.max(MIN_COLLAPSED_ISLAND_WIDTH, width)) + Math.round(widthExtra);
}

const MAX_ALIGNMENT_NUDGE = 4;

export function alignCollapsedIslandWidth(
  width: number,
  stageWidth: number,
  devicePixelRatio: number,
  widthExtra = 0,
  maxWidth = MAX_COLLAPSED_ISLAND_WIDTH + widthExtra,
  minWidth = MIN_COLLAPSED_ISLAND_WIDTH + widthExtra,
) {
  const isAligned = (candidate: number) => {
    const left = ((stageWidth - candidate) / 2) * devicePixelRatio;
    return Math.abs(left - Math.round(left)) < 0.001;
  };

  for (let nudge = 0; nudge <= MAX_ALIGNMENT_NUDGE; nudge++) {
    for (const candidate of [width - nudge, width + nudge]) {
      if (
        candidate >= minWidth &&
        candidate <= maxWidth &&
        isAligned(candidate)
      ) {
        return candidate;
      }
    }
  }

  return width;
}

export function getBareCollapsedWidth(contentWidth: number, widthExtra = 0) {
  return Math.max(MIN_BARE_COLLAPSED_WIDTH, Math.ceil(contentWidth) + Math.max(0, Math.round(widthExtra)));
}

export function getTodoScrollStartRows(maxPanelHeight: number) {
  return (
    TODO_GROW_START_ROWS +
    Math.max(0, Math.floor((maxPanelHeight - BASE_EXPANDED_ISLAND_HEIGHT) / TODO_ROW_HEIGHT))
  );
}
