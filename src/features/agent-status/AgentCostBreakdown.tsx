import { useMemo, useState } from "react";
import { SettingsChoice } from "../../components/settings/SettingsChoice";
import { useTranslation } from "../../i18n";
import type { AgentCost } from "./api";
import {
  formatShare,
  overviewCostRows,
  rankedCostRows,
  type CostBreakdownPeriod,
  type CostBreakdownTab,
} from "./costBreakdown";
import { formatUsd } from "./quotaAlerts";
import "./AgentCostBreakdown.css";

export function AgentCostBreakdown({ cost }: { cost: AgentCost }) {
  const text = useTranslation().settings.agent.cost;
  const [tab, setTab] = useState<CostBreakdownTab>("overview");
  const [period, setPeriod] = useState<CostBreakdownPeriod>("day");

  const result = useMemo(() => {
    if (tab === "overview") {
      return overviewCostRows(cost, period, {
        claude: text.providerClaude,
        codex: text.providerCodex,
      });
    }
    const items = tab === "project" ? cost.breakdown?.byProject : cost.breakdown?.byModel;
    return rankedCostRows(items, period, {
      noProjectLabel: text.noProject,
      otherLabel: text.otherItems,
    });
  }, [cost, period, tab, text]);

  return (
    <div className="agent-cost-breakdown" data-cost-breakdown="">
      <div className="agent-cost-breakdown__bar">
        <SettingsChoice<CostBreakdownTab>
          value={tab}
          ariaLabel={text.breakdownLabel}
          options={[
            { value: "overview", label: text.tabs.overview },
            { value: "project", label: text.tabs.project },
            { value: "model", label: text.tabs.model },
          ]}
          onChange={setTab}
        />
        <SettingsChoice<CostBreakdownPeriod>
          value={period}
          ariaLabel={text.periodLabel}
          options={[
            { value: "day", label: text.periods.day },
            { value: "week", label: text.periods.week },
          ]}
          onChange={setPeriod}
        />
      </div>
      {result.rows.length === 0 ? (
        <p className="agent-cost-breakdown__empty" data-cost-empty="true">
          {period === "day" ? text.emptyDay : text.emptyWeek}
        </p>
      ) : (
        <ol className="agent-cost-breakdown__list" data-cost-tab={tab} data-cost-period={period}>
          {result.rows.map((row) => (
            <li
              key={row.key}
              className={row.isOther ? "agent-cost-breakdown__row agent-cost-breakdown__row--other" : "agent-cost-breakdown__row"}
              data-cost-key={row.key}
            >
              <div className="agent-cost-breakdown__head">
                <span className="agent-cost-breakdown__name" title={row.path ?? row.label}>
                  {row.label}
                </span>
                <span className="agent-cost-breakdown__meta">
                  <strong className="agent-cost-breakdown__amount">{formatUsd(row.amount)}</strong>
                  <span className="agent-cost-breakdown__share">{formatShare(row.share)}</span>
                </span>
              </div>
              <span className="agent-cost-breakdown__track" aria-hidden="true">
                <span className="agent-cost-breakdown__fill" style={{ width: `${Math.max(2, Math.round(row.share * 100))}%` }} />
              </span>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
