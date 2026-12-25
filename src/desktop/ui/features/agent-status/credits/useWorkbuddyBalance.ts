import { useEffect, useMemo, useState } from "react";
import { getWorkbuddyBalance } from "../../../lib/agent-usage/api";
import { mayHaveBalance, readsBalance, withBalance } from "../../../lib/agent-usage/balance";
import type { WorkbuddyBalance } from "../../../lib/agent-usage/types";
import type { IslandSettings } from "../../../lib/settings/types";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import type { AgentUsages } from "../usage";

const ASK_MS = 60_000;
const SETTLE_MS = 500;

type BalanceSettings = Pick<IslandSettings, "agentStatusEnabled" | "agentShowUsage" | "agentHiddenProviders" | "agentUsageHidden">;

type IslandView = { mode: string; page: string; alertPopup: boolean };

function showsWorkbuddy(settings: BalanceSettings): boolean {
  return settings.agentStatusEnabled && settings.agentShowUsage && !settings.agentHiddenProviders.includes("workbuddy") && !settings.agentUsageHidden.includes("workbuddy");
}

export function useWorkbuddyBalance(usages: AgentUsages, settings: BalanceSettings, island: IslandView): AgentUsages {
  const allowed = readsBalance(useBuiltinConfig("claude-usage"));
  const [asked, setAsked] = useState<WorkbuddyBalance | null>(null);
  const usageOnScreen = island.mode === "expanded" && island.page === "agents" && !island.alertPopup;
  const asks = usageOnScreen && allowed && showsWorkbuddy(settings) && mayHaveBalance(usages.credits.workbuddy);

  useEffect(() => {
    if (!asks) return;
    let cancelled = false;
    const ask = () => void getWorkbuddyBalance().then(
      (balance) => { if (!cancelled) setAsked(balance); },
      (error: unknown) => console.error("Failed to ask for the WorkBuddy credits left", error),
    );
    const first = window.setTimeout(() => { if (!document.hidden) ask(); }, SETTLE_MS);
    const stop = visibilityInterval(ask, ASK_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(first);
      stop();
    };
  }, [asks]);

  useEffect(() => {
    if (!allowed) setAsked(null);
  }, [allowed]);

  return useMemo(() => {
    const { workbuddy } = usages.credits;
    if (!workbuddy) return usages;
    const shown = withBalance(workbuddy, allowed, asked);
    return shown === workbuddy ? usages : { ...usages, credits: { ...usages.credits, workbuddy: shown } };
  }, [usages, allowed, asked]);
}
