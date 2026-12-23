import { openUrl } from "@tauri-apps/plugin-opener";
import type { WorkbuddyEdition } from "../../../lib/agent-usage/types";

export const WORKBUDDY_USAGE_PAGES: Readonly<Record<WorkbuddyEdition, string>> = {
  cn: "https://www.workbuddy.cn/profile/plans-usage",
  ai: "https://www.workbuddy.ai/profile/plans-usage",
};

export function openWorkbuddyUsagePage(edition: WorkbuddyEdition): Promise<void> {
  return openUrl(WORKBUDDY_USAGE_PAGES[edition]);
}
