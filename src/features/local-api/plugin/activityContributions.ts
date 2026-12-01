import type { Translations } from "../../../i18n";
import { LINE_PRIORITY, type IslandContribution } from "../../plugin-kernel/islandContributions.ts";
import { lineActivity, noticeActivity, percentText, type LocalApiActivity } from "../activities/activityModel.ts";

export const ACTIVITY_LINE = "local-api.activity";
export const ACTIVITY_NOTICE = "local-api.activity";
const ICON_TEXT = "MM";

export function activityContributions(list: readonly LocalApiActivity[], t: Translations): IslandContribution[] {
  const line = lineActivity(list);
  if (!line) return [];
  const status = percentText(line.progress) ?? t.activities.states[line.state];
  const others = list.length - 1;
  const contributions: IslandContribution[] = [{
    kind: "line",
    item: ACTIVITY_LINE,
    priority: line.state === "waiting" ? LINE_PRIORITY.activityWaiting : LINE_PRIORITY.activity,
    measure: `${ICON_TEXT}${line.title} ${status}${others > 0 ? ` ${t.activities.more(others)}` : ""}`,
    label: t.activities.label(line.name, line.title, status),
  }];
  if (noticeActivity(list)) contributions.push({ kind: "notice", item: ACTIVITY_NOTICE }, { kind: "reveal", reveal: "allowed" });
  return contributions;
}
