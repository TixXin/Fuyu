import type { CollapseMode, ExpandTrigger, PageCollapseModes } from "../../lib/settings/types";

export function resolvePageCollapseMode(
  collapseMode: CollapseMode,
  pageCollapseModes?: PageCollapseModes,
  page?: string,
): CollapseMode {
  const override = page ? pageCollapseModes?.[page] : undefined;
  if (override === "leave" || override === "outside" || override === "manual") {
    return override;
  }
  return collapseMode;
}

export function shouldCollapseOnLeave({
  expandTrigger,
  clickCollapseOnLeave = false,
  collapseMode,
  pageCollapseModes,
  page,
  openedByHover,
  quiet,
  hasOpenPopup,
  holdOpen = false,
}: {
  expandTrigger?: ExpandTrigger;
  clickCollapseOnLeave?: boolean;
  collapseMode?: CollapseMode;
  pageCollapseModes?: PageCollapseModes;
  page?: string;
  openedByHover: boolean;
  quiet: boolean;
  hasOpenPopup: boolean;
  holdOpen?: boolean;
}): boolean {
  if (hasOpenPopup || quiet || holdOpen) return false;
  if (collapseMode !== undefined) {
    return resolvePageCollapseMode(collapseMode, pageCollapseModes, page) === "leave";
  }
  return expandTrigger === "hover" || clickCollapseOnLeave || openedByHover;
}

export function shouldCollapseOnBlur({
  expanded,
  collapseMode,
  pageCollapseModes,
  page,
  holdOpen = false,
}: {
  expanded: boolean;
  collapseMode: CollapseMode;
  pageCollapseModes?: PageCollapseModes;
  page?: string;
  holdOpen?: boolean;
}): boolean {
  if (!expanded || holdOpen) return false;
  return resolvePageCollapseMode(collapseMode, pageCollapseModes, page) !== "manual";
}

export function shouldShowCollapseButton({
  collapseMode,
  pageCollapseModes,
  page,
  holdOpen = false,
}: {
  collapseMode: CollapseMode;
  pageCollapseModes?: PageCollapseModes;
  page?: string;
  holdOpen?: boolean;
}): boolean {
  return holdOpen || resolvePageCollapseMode(collapseMode, pageCollapseModes, page) === "manual";
}

export function shouldAllowBlankCollapse({
  collapseMode,
  pageCollapseModes,
  page,
}: {
  collapseMode: CollapseMode;
  pageCollapseModes?: PageCollapseModes;
  page?: string;
}): boolean {
  return resolvePageCollapseMode(collapseMode, pageCollapseModes, page) !== "manual";
}
