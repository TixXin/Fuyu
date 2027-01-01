import { useCallback, useEffect, useMemo, useState } from "react";
import { getWorkbuddyBalance } from "../../../lib/agent-usage/api";
import { mayHaveBalance, readsBalance, withBalance } from "../../../lib/agent-usage/balance";
import type { HoverUsage, WorkbuddyBalance } from "../../../lib/agent-usage/types";
import type { IslandSettings } from "../../../lib/settings/types";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import { getHoverUsage } from "../api";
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

export function useWorkbuddyReread(usages: AgentUsages, allowed: boolean) {
  const [freshUsage, setFreshUsage] = useState<{ usage: HoverUsage; readAt: number } | null>(null);
  const [freshBalance, setFreshBalance] = useState<{ balance: WorkbuddyBalance; readAt: number } | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const [usage, balance] = await Promise.all([
        getHoverUsage("workbuddy", true).catch((error: unknown) => {
          console.error("Failed to refresh WorkBuddy credits", error);
          return null;
        }),
        allowed
          ? getWorkbuddyBalance(true).catch((error: unknown) => {
              console.error("Failed to refresh WorkBuddy balance", error);
              return null;
            })
          : Promise.resolve(null),
      ]);
      const readAt = Date.now();
      if (usage) setFreshUsage({ usage, readAt });
      if (balance) setFreshBalance({ balance, readAt });
    } finally {
      setRefreshing(false);
    }
  }, [allowed]);

  useEffect(() => {
    if (!allowed) setFreshBalance(null);
  }, [allowed]);

  const shown = useMemo(() => {
    const current = usages.credits.workbuddy;
    const base = freshUsage && (!current || freshUsage.readAt >= usages.readAt) ? freshUsage.usage : current;
    if (!base) return usages;
    const fallbackBalance = base.balance ?? current?.balance ?? null;
    const pickedBalance = freshBalance && (!fallbackBalance || freshBalance.readAt >= (fallbackBalance.updatedAt ?? 0))
      ? freshBalance.balance
      : fallbackBalance;
    const next = withBalance(base, allowed, pickedBalance);
    const readAt = freshUsage ? Math.max(usages.readAt, freshUsage.readAt) : usages.readAt;
    if (next === current && readAt === usages.readAt) return usages;
    return { ...usages, credits: { ...usages.credits, workbuddy: next }, readAt };
  }, [usages, freshUsage, freshBalance, allowed]);

  return { usages: shown, refresh, refreshing };
}
