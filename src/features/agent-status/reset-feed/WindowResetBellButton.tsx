import { Bell, BellRing } from "lucide-react";
import { RowMenu, type RowMenuGroup, type RowMenuItem } from "../../../components/list/RowMenu";
import { useTranslation } from "../../../i18n";
import type { QuotaAgent, QuotaWindow } from "../quotaAlerts";
import type { AgentUsages } from "../usage";
import { formatRemainingSpan, RESET_PROVIDER_LABELS } from "./model";
import { useWindowResetSubs } from "./useWindowResetSubs";
import { hasWindowSub, subscribableWindows, windowSubKey } from "./windowSubs";

function windowName(window: QuotaWindow, quotaText: { fiveHour: string; sevenDay: string; thirdPartyFiveHour: string; thirdPartySevenDay: string }): string {
  if (window === "fiveHour") return quotaText.fiveHour;
  if (window === "sevenDay") return quotaText.sevenDay;
  if (window === "3p5h") return quotaText.thirdPartyFiveHour;
  if (window === "3p7d") return quotaText.thirdPartySevenDay;
  return window;
}

function agentLabel(agent: QuotaAgent): string {
  return RESET_PROVIDER_LABELS[agent];
}

export function WindowResetBellButton({
  usages,
  hiddenProviders,
}: {
  usages: AgentUsages;
  hiddenProviders: readonly string[];
}) {
  const t = useTranslation();
  const [subs, toggle] = useWindowResetSubs();
  const now = usages.readAt || Date.now();
  const windows = subscribableWindows(usages, hiddenProviders, now);
  if (windows.length === 0) return null;

  const activeCount = windows.filter((item) => hasWindowSub(subs, item.agent, item.window)).length;
  const label = activeCount > 0 ? t.agent.officialReset.windowBellActive(activeCount) : t.agent.officialReset.windowBell;
  const items: RowMenuItem[] = windows.map((item) => {
    const selected = hasWindowSub(subs, item.agent, item.window);
    const span = formatRemainingSpan(item.resetsAt - now, t.agent.officialReset);
    return {
      key: windowSubKey(item.agent, item.window),
      label: `${agentLabel(item.agent)} · ${windowName(item.window, t.agent.quota)} (${span})`,
      selected,
      onSelect: () => toggle(item),
    };
  });
  const groups: RowMenuGroup[] = [
    {
      key: "window-subs",
      label: t.agent.officialReset.windowBellGroup,
      selection: "checkbox",
      keepOpen: true,
      items,
    },
  ];

  return (
    <RowMenu
      label={label}
      groups={groups}
      buttonClassName={`agent-usage__bell-button${activeCount > 0 ? " agent-usage__bell-button--active" : ""}`}
    >
      {activeCount > 0 ? <BellRing size={12} strokeWidth={2.2} aria-hidden="true" /> : <Bell size={12} strokeWidth={2} aria-hidden="true" />}
    </RowMenu>
  );
}
