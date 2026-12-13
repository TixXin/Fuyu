import { useEffect, useState } from "react";
import { SettingsAdvanced } from "../../components/settings/SettingsAdvanced";
import { SettingsFootnote } from "../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsNumberRow } from "../../components/settings/SettingsNumberRow";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";
import { AgentCostBreakdown } from "./AgentCostBreakdown";
import { AgentRelayKeyRow } from "./AgentRelayKeyRow";
import { AGENT_COST_BUDGET_MAX } from "./agentSettings";
import { getAgentCost, type AgentCost } from "./api";
import { formatUsd, spentIn } from "./quotaAlerts";
import "./AgentCostSettings.css";

type Props = { settings: IslandSettings; onSettingsChange: (settings: IslandSettings) => void };

function useAgentCost(): AgentCost | null | undefined {
  const [cost, setCost] = useState<AgentCost | null | undefined>(undefined);
  useEffect(() => {
    let alive = true;
    getAgentCost().then(
      (next) => alive && setCost(next),
      (error: unknown) => {
        console.error("Failed to read the agent cost for the settings", error);
        if (alive) setCost(null);
      },
    );
    return () => {
      alive = false;
    };
  }, []);
  return cost;
}

export function AgentCostSettings({ settings, onSettingsChange }: Props) {
  const t = useTranslation();
  const text = t.settings.agent.cost;
  const cost = useAgentCost();
  const update = (patch: Partial<IslandSettings>) => onSettingsChange({ ...settings, ...patch });
  const fiveHour = cost ? cost.claude.fiveHour + cost.codex.fiveHour : 0;
  const unpriced = cost ? [...new Set([...cost.claude.unpriced, ...cost.codex.unpriced])] : [];
  const spent = cost === undefined ? text.reading : cost ? text.spent({ today: formatUsd(spentIn(cost, "day")), week: formatUsd(spentIn(cost, "week")), fiveHour: formatUsd(fiveHour) }) : text.unavailable;
  const prices = cost?.pricesUpdatedAt ? text.prices(new Date(cost.pricesUpdatedAt).toLocaleDateString()) : text.builtInPrices;

  return (
    <>
      <SettingsGroup title={text.title} hint={text.hint} footer={<SettingsFootnote text={prices} />}>
        <SettingsRow title={text.spentTitle} description={unpriced.length > 0 ? text.unpriced(unpriced.join(", ")) : undefined} control={<span className="agent-cost__spent" role="status">{spent}</span>} />
        {cost ? <AgentCostBreakdown cost={cost} /> : null}
        <SettingsNumberRow title={text.daily} hint={text.dailyHint} value={settings.agentCostBudgetDaily} min={0} max={AGENT_COST_BUDGET_MAX} unit={text.unit} onChange={(agentCostBudgetDaily) => update({ agentCostBudgetDaily })} />
        <SettingsNumberRow title={text.weekly} hint={text.weeklyHint} value={settings.agentCostBudgetWeekly} min={0} max={AGENT_COST_BUDGET_MAX} unit={text.unit} onChange={(agentCostBudgetWeekly) => update({ agentCostBudgetWeekly })} />
      </SettingsGroup>
      <SettingsGroup title={text.relayTitle} footer={<SettingsFootnote text={text.relayHint} />}>
        <SettingsAdvanced label={text.relayOpen}>
          <AgentRelayKeyRow provider="openrouter" />
          <AgentRelayKeyRow provider="newapi" />
          <AgentRelayKeyRow provider="sub2api" />
        </SettingsAdvanced>
      </SettingsGroup>
    </>
  );
}
