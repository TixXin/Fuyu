import { isLargeFontScale } from "./fontScale.ts";

export const CONTENT_MAX_WIDTH = 720;
export const SESSION_MAX_WIDTH = 760;
export const MODAL_MAX_WIDTH = 520;
export const SHEET_MAX_WIDTH = 680;
export const NARROW_WIDTH = 380;
export const TABLET_WIDTH = 680;
export const COMPACT_SINGLE_COL_WIDTH = 360;

export type LayoutMetrics = {
  width: number;
  height: number;
  fontScale: number;
  narrow: boolean;
  tablet: boolean;
  largeFont: boolean;
  singleColumn: boolean;
  horizontalPadding: number;
  contentWidth: number;
  sessionWidth: number;
  modalWidth: number;
  sheetWidth: number;
};

export function computeLayoutMetrics(width: number, height: number, fontScale: number): LayoutMetrics {
  const safeWidth = Number.isFinite(width) && width > 0 ? width : 390;
  const safeHeight = Number.isFinite(height) && height > 0 ? height : 844;
  const safeScale = Number.isFinite(fontScale) && fontScale > 0 ? fontScale : 1;
  const narrow = safeWidth <= NARROW_WIDTH;
  const tablet = safeWidth >= TABLET_WIDTH;
  const largeFont = isLargeFontScale(safeScale);
  const singleColumn = largeFont || safeWidth < COMPACT_SINGLE_COL_WIDTH;
  const horizontalPadding = narrow ? 12 : tablet ? 24 : 16;
  return {
    width: safeWidth,
    height: safeHeight,
    fontScale: safeScale,
    narrow,
    tablet,
    largeFont,
    singleColumn,
    horizontalPadding,
    contentWidth: Math.min(safeWidth, CONTENT_MAX_WIDTH),
    sessionWidth: Math.min(safeWidth, SESSION_MAX_WIDTH),
    modalWidth: Math.min(Math.max(280, safeWidth - 32), MODAL_MAX_WIDTH),
    sheetWidth: Math.min(safeWidth, SHEET_MAX_WIDTH),
  };
}
