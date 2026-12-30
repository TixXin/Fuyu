import type { IslandLineContribution } from "../../features/plugin-kernel/islandContributions.ts";
import { measuredLine, shownLine } from "../../features/plugin-kernel/islandContributions.ts";
import type { CollapsedWidthMode } from "../../lib/settings/types";
import { alignCollapsedIslandWidth, getBareCollapsedWidth, getCollapsedIslandWidth, getNoticeIslandWidth, MAX_COLLAPSED_ISLAND_WIDTH, maxCollapsedIslandWidth, resolveCollapsedModeWidth } from "./layout.ts";

const TODO_CENTER_GAP = 6;
const NOTICE_EXTRA_WIDTH = 180;
const CENTER_CLEARANCE_PAIR = 8;

export type CollapsedWidthInput = {
  lines: readonly IslandLineContribution[];
  noticeText: string | null;
  appName: string;
  showTitle: boolean;
  widthExtra: number;
  peeking: boolean;
  center: boolean;
  centerWidth: number;
  sideWidth: number;
  fitWidth?: number;
  contentWidth?: number;
  contentLinearWidth?: number;
  contentHasCenter?: boolean;
  overflowHeld?: boolean;
  alerted?: boolean;
  collapsedScale?: number;
  widthMode?: CollapsedWidthMode;
  fixedWidth?: number;
  stripPercent?: number;
  roomWidth?: number;
  cap?: number;
  viewportWidth: number;
  devicePixelRatio: number;
};

export function noticeWidthText(notice: { measure?: string | null } | null, fallbacks: readonly (string | null | undefined)[]): string | null {
  if (notice === null) return null;
  return [notice.measure, ...fallbacks].find((text) => text != null) ?? "";
}

export function collapsedWidth({ lines, noticeText, appName, showTitle, widthExtra, peeking, center, centerWidth, sideWidth, fitWidth = 0, contentWidth = 0, contentLinearWidth = 0, contentHasCenter = false, overflowHeld = false, alerted = false, collapsedScale = 1, widthMode = "auto", fixedWidth = 480, stripPercent = 85, roomWidth, cap = maxCollapsedIslandWidth(collapsedScale, { widthExtra, roomWidth }, widthMode), viewportWidth, devicePixelRatio }: CollapsedWidthInput) {
  const modeTarget = resolveCollapsedModeWidth({ mode: widthMode, fixedWidth, stripPercent, scale: collapsedScale, roomWidth, cap });
  if (modeTarget !== null) {
    return alignCollapsedIslandWidth(modeTarget, viewportWidth, devicePixelRatio, 0, cap, modeTarget);
  }
  const fit = (width: number) => fitWidth > 0
    ? alignCollapsedIslandWidth(Math.min(cap, width + fitWidth), viewportWidth, devicePixelRatio, widthExtra, cap)
    : alignCollapsedIslandWidth(Math.min(cap, width), viewportWidth, devicePixelRatio, widthExtra, Math.min(cap, MAX_COLLAPSED_ISLAND_WIDTH + widthExtra));
  if (noticeText !== null) {
    const noticeWidth = Math.min(cap, getNoticeIslandWidth(noticeText, sideWidth + NOTICE_EXTRA_WIDTH, widthExtra) + fitWidth);
    return alignCollapsedIslandWidth(noticeWidth, viewportWidth, devicePixelRatio, widthExtra, cap);
  }
  const line = measuredLine(lines);
  const text = line?.measure ?? (showTitle ? appName : "");
  if (text === "" && contentWidth > 0 && !peeking && !alerted && !overflowHeld && shownLine(lines) === null) {
    const centerCrowded = contentHasCenter && contentLinearWidth > 0 && contentWidth + CENTER_CLEARANCE_PAIR > cap;
    const chosen = centerCrowded ? contentLinearWidth : contentWidth;
    const width = Math.min(cap, getBareCollapsedWidth(chosen, widthExtra));
    return alignCollapsedIslandWidth(width, viewportWidth, devicePixelRatio, widthExtra, cap, width);
  }
  const patternWidth = !center ? 0 : line?.center ? centerWidth + TODO_CENTER_GAP : text === "" && !peeking ? centerWidth : 0;
  const extraWidth = sideWidth + (line?.extra ?? 0) + patternWidth;
  return fit(getCollapsedIslandWidth(text, extraWidth, widthExtra));
}
