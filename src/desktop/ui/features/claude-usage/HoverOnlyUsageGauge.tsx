import { useMemo } from "react";
import { Gauge } from "lucide-react";
import { hoverLineText } from "../../lib/agent-usage/groups";
import { IslandHoverCard } from "../../components/IslandHoverCard";
import { useTranslation } from "../../i18n";
import { hoverProviderLines, type HoverUsageProvider } from "./usageRing";
import { useHoverUsages } from "./useHoverUsages";
import "./ClaudeUsageGauge.css";

type HoverOnlyUsageGaugeProps = {
  providers: readonly HoverUsageProvider[];
  islandHovered?: boolean;
  dataProvider?: string;
  accentColor?: string;
};

export function HoverOnlyUsageGauge({ providers, islandHovered = true, dataProvider = "hover", accentColor }: HoverOnlyUsageGaugeProps) {
  const t = useTranslation();
  const { items, now, refresh, askBalance } = useHoverUsages(providers);
  const lines = useMemo(
    () => providers.flatMap((provider) => hoverProviderLines(items[provider.id], provider, now, t.claudeUsage)),
    [providers, items, now, t],
  );
  const label = t.claudeUsage.hoverOnlyLabel(lines.map(hoverLineText).join("; "));

  return (
    <IslandHoverCard lines={lines} suppressed={!islandHovered} onOpen={askBalance}>
      <button
        className="claude-usage-gauge"
        type="button"
        data-provider={dataProvider}
        aria-label={label}
        onClick={(event) => {
          event.stopPropagation();
          refresh();
        }}
      >
        <Gauge size={14} strokeWidth={2.1} color={accentColor} aria-hidden="true" />
      </button>
    </IslandHoverCard>
  );
}
