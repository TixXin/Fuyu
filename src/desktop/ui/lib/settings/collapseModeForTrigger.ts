import type { CollapseMode, ExpandTrigger } from "./types";

export function collapseModeForTrigger(
  current: CollapseMode,
  previous: ExpandTrigger,
  next: ExpandTrigger,
): CollapseMode {
  if (current === "manual" || previous === next) return current;
  if (next === "hover") return "leave";
  return previous === "hover" ? "outside" : current;
}
