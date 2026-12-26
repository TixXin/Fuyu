import { useMemo } from "react";
import { hoverLineText } from "../../lib/agent-usage/groups";
import { IslandHoverCard, type HoverCardLine } from "../../components/IslandHoverCard";
import { MiniRing } from "../../components/MiniRing";
import { useTranslation } from "../../i18n";
import { CLAUDE_USAGE_RING_SIZE, USAGE_PROVIDERS, usageCardLines, usageRings, type UsageProvider } from "./usageRing";
import { useClaudeUsage } from "./useClaudeUsage";
import "./ClaudeUsageGauge.css";

type ClaudeUsageGaugeProps = {
  provider?: UsageProvider;
  islandHovered?: boolean;
  showRemaining?: boolean;
  extraLines?: readonly HoverCardLine[];
  onRefreshExtra?: () => void;
  onOpen?: () => void;
};

export function ClaudeUsageGauge({
  provider = USAGE_PROVIDERS[0],
  islandHovered = true,
  showRemaining = false,
  extraLines,
  onRefreshExtra,
  onOpen,
}: ClaudeUsageGaugeProps) {
  const t = useTranslation();
  const { usage, agentsOff, now, refresh } = useClaudeUsage(provider.id);
  const rings = useMemo(() => usageRings(usage, now, showRemaining, provider.color), [usage, now, showRemaining, provider]);
  const lines = useMemo(() => {
    const card = usageCardLines(usage, now, t.claudeUsage, showRemaining, provider);
    const base = agentsOff ? [card[0], { text: t.claudeUsage.needsAgents, muted: true }] : card;
    return extraLines && extraLines.length > 0 ? [...base, ...extraLines] : base;
  }, [usage, agentsOff, now, t, showRemaining, provider, extraLines]);
  const label = t.claudeUsage.ringLabel(lines.map(hoverLineText).join("; "));

  return (
    <IslandHoverCard lines={lines} suppressed={!islandHovered} onOpen={onOpen}>
      <button
        className="claude-usage-gauge"
        type="button"
        data-provider={provider.id}
        aria-label={label}
        onClick={(event) => {
          event.stopPropagation();
          refresh();
          onRefreshExtra?.();
        }}
      >
        <MiniRing rings={rings} size={CLAUDE_USAGE_RING_SIZE} ariaLabel={label} />
      </button>
    </IslandHoverCard>
  );
}
