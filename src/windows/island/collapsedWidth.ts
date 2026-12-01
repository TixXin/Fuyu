import type { IslandLineContribution } from "../../features/plugin-kernel/islandContributions.ts";
import { measuredLine, shownLine } from "../../features/plugin-kernel/islandContributions.ts";
import { alignCollapsedIslandWidth, getBareCollapsedWidth, getCollapsedIslandWidth, getNoticeIslandWidth, MAX_COLLAPSED_ISLAND_WIDTH, maxCollapsedIslandWidth } from "./layout.ts";

const TODO_CENTER_GAP = 6;
const NOTICE_EXTRA_WIDTH = 180;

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
  overflowHeld?: boolean;
  alerted?: boolean;
  collapsedScale?: number;
  cap?: number;
  viewportWidth: number;
  devicePixelRatio: number;
};

export function collapsedWidth({ lines, noticeText, appName, showTitle, widthExtra, peeking, center, centerWidth, sideWidth, fitWidth = 0, contentWidth = 0, overflowHeld = false, alerted = false, collapsedScale = 1, cap = maxCollapsedIslandWidth(collapsedScale, { widthExtra }), viewportWidth, devicePixelRatio }: CollapsedWidthInput) {
  const fit = (width: number) => fitWidth > 0
    ? alignCollapsedIslandWidth(Math.min(cap, width + fitWidth), viewportWidth, devicePixelRatio, widthExtra, cap)
    : alignCollapsedIslandWidth(Math.min(cap, width), viewportWidth, devicePixelRatio, widthExtra, Math.min(cap, MAX_COLLAPSED_ISLAND_WIDTH + widthExtra));
  if (noticeText !== null) return fit(getNoticeIslandWidth(noticeText, sideWidth + NOTICE_EXTRA_WIDTH, widthExtra));
  const line = measuredLine(lines);
  const text = line?.measure ?? (showTitle ? appName : "");
  if (text === "" && contentWidth > 0 && !peeking && !alerted && !overflowHeld && shownLine(lines) === null) {
    const width = Math.min(cap, getBareCollapsedWidth(contentWidth, widthExtra));
    return alignCollapsedIslandWidth(width, viewportWidth, devicePixelRatio, widthExtra, cap, width);
  }
  const patternWidth = !center ? 0 : line?.center ? centerWidth + TODO_CENTER_GAP : text === "" && !peeking ? centerWidth : 0;
  const extraWidth = sideWidth + (line?.extra ?? 0) + patternWidth;
  return fit(getCollapsedIslandWidth(text, extraWidth, widthExtra));
}
