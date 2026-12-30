import { useMemo } from "react";
import { Gauge, RefreshCw } from "lucide-react";
import { balanceView, formatCredit } from "../../../lib/agent-usage/balance";
import { hoverLineText } from "../../../lib/agent-usage/groups";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { WidgetFrame } from "../../../components/island-widget/WidgetFrame";
import { MiniRing } from "../../../components/MiniRing";
import { useTranslation } from "../../../i18n";
import { runIslandAction } from "../../plugin-kernel/useIslandContributions";
import { defineSlot, type IslandWidgetMeta, type IslandWidgetProps } from "../../plugin-kernel/slots";
import {
  hasRingNumbers,
  hoverProviderLines,
  nextUsageReset,
  USAGE_PROVIDERS,
  usageCardLines,
  usageRings,
  WORKBUDDY_PROVIDER,
  type UsageProvider,
} from "../usageRing";
import { useClaudeUsage } from "../useClaudeUsage";
import { useHoverUsages } from "../useHoverUsages";
import { useUsageConfig } from "../useUsageConfig";
import {
  ANTIGRAVITY_WIDGET,
  CLAUDE_CODE_WIDGET,
  CODEX_WIDGET,
  CURSOR_WIDGET,
  GLM_WIDGET,
  KIMI_WIDGET,
  OPEN_AGENTS_ACTION,
  OPEN_USAGE_SETTINGS_ACTION,
  WORKBUDDY_USAGE_WIDGET,
} from "./widgets.ts";
import "./widget.css";

const widgetSlot = defineSlot<IslandWidgetProps, IslandWidgetMeta>("island.widget/v1");
const WORKBUDDY_LIST = [WORKBUDDY_PROVIDER] as const;

const openSettings = () => void runIslandAction(OPEN_USAGE_SETTINGS_ACTION);

function UsageWidget({ provider }: { provider: UsageProvider }) {
  const t = useTranslation();
  const text = t.claudeUsage;
  const [{ show }] = useUsageConfig();
  const remaining = show === "remaining";
  const { usage, agentsOff, now, refresh } = useClaudeUsage(provider.id);
  const rings = useMemo(() => usageRings(usage, now, remaining, provider.color), [usage, now, remaining, provider]);
  const details = useMemo(() => usageCardLines(usage, now, text, remaining, provider).map(hoverLineText).join("\n"), [usage, now, text, remaining, provider]);
  const label = t.islandWidgets.widgets.usage(provider.name);
  const percent = (index: number) => `${Math.round((rings[index]?.value ?? 0) * 100)}%`;
  const reset = nextUsageReset(usage, now);
  const onAgentsPage = provider.id === "claudeCode" || provider.id === "codex";
  const open = () => {
    if (!onAgentsPage || !runIslandAction(OPEN_AGENTS_ACTION)) refresh();
  };
  if (!hasRingNumbers(usage, now)) {
    const hint = agentsOff ? `${details}\n${text.needsAgents}` : details;
    return (
      <WidgetFrame icon={Gauge} title={provider.name} className="usage-widget">
        <div className="usage-widget__empty" title={hint}>
          <span>{agentsOff ? text.widget.agentsOff : text.widget.noData}</span>
          <button type="button" onClick={clickOnly(openSettings)}>
            {text.widget.setUp}
          </button>
        </div>
      </WidgetFrame>
    );
  }
  return (
    <WidgetFrame icon={Gauge} title={provider.name} className="usage-widget">
      <button className="usage-widget__body" type="button" title={details} aria-label={`${label}: ${details}`} onClick={clickOnly(open)}>
        <span className="usage-widget__top">
          <MiniRing rings={rings} size={30} strokeWidth={3.5} gap={1.5} ariaLabel={label} />
          <dl className="usage-widget__numbers">
            <dt>{text.fiveHour}</dt>
            <dd>{percent(0)}</dd>
            <dt>{text.sevenDay}</dt>
            <dd>{percent(1)}</dd>
          </dl>
        </span>
        {reset ? <span className="usage-widget__reset">{text.widget.resets(reset)}</span> : null}
      </button>
    </WidgetFrame>
  );
}

function WorkbuddyUsageWidget() {
  const t = useTranslation();
  const text = t.claudeUsage;
  const [{ show }] = useUsageConfig();
  const { items, now, refresh, refreshing } = useHoverUsages(WORKBUDDY_LIST);
  const item = items.workbuddy;
  const details = useMemo(
    () => hoverProviderLines(item, WORKBUDDY_PROVIDER, now, text).map(hoverLineText).join("\n"),
    [item, now, text],
  );
  const left = item?.balance ? balanceView(item.balance, text.balance) : null;
  const leftValue = show === "remaining" ? left?.value ?? null : null;
  const credits = item?.credits ?? null;
  const label = t.islandWidgets.widgets.usage(WORKBUDDY_PROVIDER.name);
  const open = () => {
    if (!runIslandAction(OPEN_AGENTS_ACTION)) refresh();
  };

  return (
    <WidgetFrame icon={Gauge} title={WORKBUDDY_PROVIDER.name} className="usage-widget usage-widget--workbuddy">
      <button
        type="button"
        className="usage-widget__refresh"
        disabled={refreshing}
        aria-busy={refreshing}
        aria-label={t.common.refresh}
        title={t.common.refresh}
        onClick={clickOnly(refresh)}
      >
        <RefreshCw size={11} strokeWidth={2.2} aria-hidden="true" />
      </button>
      {credits || (left !== null && leftValue !== null) ? (
        <button className="usage-widget__body" type="button" title={details} aria-label={`${label}: ${details}`} onClick={clickOnly(open)}>
          <span className="usage-widget__credit">
            <strong>{leftValue !== null ? leftValue : formatCredit(credits?.sevenDay ?? 0)}</strong>
            <small>{leftValue !== null && left !== null ? left.unit : text.creditsTitle}</small>
          </span>
          <span className="usage-widget__reset">
            {leftValue !== null && left !== null
              ? left.used ?? (credits ? text.balance.usedWeek(formatCredit(credits.sevenDay)) : left.brief)
              : credits
                ? `${text.creditsToday} ${formatCredit(credits.today)}`
                : ""}
          </span>
        </button>
      ) : (
        <div className="usage-widget__empty" title={details}>
          <span>{text.widget.noData}</span>
          <button type="button" disabled={refreshing} onClick={clickOnly(refresh)}>
            {t.common.refresh}
          </button>
        </div>
      )}
    </WidgetFrame>
  );
}

widgetSlot.add({ ...CLAUDE_CODE_WIDGET, component: function ClaudeCodeUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[0]} />; } }, CLAUDE_CODE_WIDGET.owner);
widgetSlot.add({ ...CODEX_WIDGET, component: function CodexUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[1]} />; } }, CODEX_WIDGET.owner);
widgetSlot.add({ ...ANTIGRAVITY_WIDGET, component: function AntigravityUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[2]} />; } }, ANTIGRAVITY_WIDGET.owner);
widgetSlot.add({ ...GLM_WIDGET, component: function GlmUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[3]} />; } }, GLM_WIDGET.owner);
widgetSlot.add({ ...KIMI_WIDGET, component: function KimiUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[4]} />; } }, KIMI_WIDGET.owner);
widgetSlot.add({ ...CURSOR_WIDGET, component: function CursorUsageWidget() { return <UsageWidget provider={USAGE_PROVIDERS[5]} />; } }, CURSOR_WIDGET.owner);
widgetSlot.add({ ...WORKBUDDY_USAGE_WIDGET, component: WorkbuddyUsageWidget }, WORKBUDDY_USAGE_WIDGET.owner);
