import { useMemo } from "react";
import { hoverLineText } from "../../lib/agent-usage/groups";
import { IslandHoverCard } from "../../components/IslandHoverCard";
import { useTranslation } from "../../i18n";
import type { CompactUsageReading } from "./compactBar";
import { usageCardLines } from "./usageRing";
import "./CompactUsageBar.css";

type CompactUsageBarProps = {
  reading: CompactUsageReading;
  now: number;
  islandHovered?: boolean;
  showRemaining?: boolean;
  onRefresh?: () => void;
};

export function CompactUsageBar({
  reading,
  now,
  islandHovered = true,
  showRemaining = false,
  onRefresh,
}: CompactUsageBarProps) {
  const t = useTranslation();
  const lines = useMemo(
    () => usageCardLines(reading.usage, now, t.claudeUsage, showRemaining, reading.provider),
    [reading.usage, reading.provider, now, t, showRemaining],
  );
  const label = t.claudeUsage.compactBarLabel(lines.map(hoverLineText).join("; "));

  return (
    <IslandHoverCard lines={lines} suppressed={!islandHovered}>
      <button
        className="compact-usage-bar"
        type="button"
        data-provider={reading.provider.id}
        data-level={reading.level}
        aria-label={label}
        onClick={(event) => {
          event.stopPropagation();
          onRefresh?.();
        }}
      >
        <span className="compact-usage-bar__track" aria-hidden="true">
          <span
            className="compact-usage-bar__fill"
            style={{ width: `${Math.round(reading.fillRatio * 100)}%`, background: reading.color }}
          />
        </span>
        <span className="compact-usage-bar__value">{reading.displayPercent}%</span>
      </button>
    </IslandHoverCard>
  );
}
