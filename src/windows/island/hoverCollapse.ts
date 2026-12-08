import type { ExpandTrigger } from "../../lib/settings/types";

export function shouldCollapseOnLeave({
  expandTrigger,
  clickCollapseOnLeave,
  openedByHover,
  quiet,
  hasOpenPopup,
}: {
  expandTrigger: ExpandTrigger;
  clickCollapseOnLeave: boolean;
  openedByHover: boolean;
  quiet: boolean;
  hasOpenPopup: boolean;
}): boolean {
  return !hasOpenPopup && !quiet && (expandTrigger === "hover" || clickCollapseOnLeave || openedByHover);
}
