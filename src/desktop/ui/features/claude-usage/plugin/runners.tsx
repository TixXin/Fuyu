import { useMemo } from "react";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandAction, useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import {
  COMPACT_USAGE_BAR_HINT,
  compactBarProviders,
} from "../compactBar";
import { usageConfig } from "../usageConfig";
import {
  HOVER_ONLY_HINT,
  needsHoverOnlyGauge,
  shownUsageProviders,
  showsWorkbuddyItem,
  usageHint,
  WORKBUDDY_HINT,
} from "../usageRing";
import { useCompactUsageBar } from "../useCompactUsageBar";
import { useUsagePresence } from "../useUsagePresence";
import { compactUsageState } from "./compactState";
import { OWNER } from "./owner.ts";
import { OPEN_USAGE_SETTINGS_ACTION } from "./widgets.ts";

type RunnerProps = {
  openSettings: (section: "agentRings") => void;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");

function UsageRings({ openSettings }: RunnerProps) {
  const raw = useBuiltinConfig(OWNER);
  const parsed = useMemo(() => usageConfig(raw), [raw]);
  const chosen = useMemo(() => shownUsageProviders(raw), [raw]);
  const shown = useUsagePresence(chosen);
  const compactProviders = useMemo(() => compactBarProviders(chosen), [chosen]);
  const remaining = parsed.show === "remaining";
  const compact = useCompactUsageBar({
    providers: compactProviders,
    mode: parsed.collapsedBar,
    threshold: parsed.collapsedBarThreshold,
    remaining,
  });
  const snapshot = useMemo(
    () => (compact.reading ? { reading: compact.reading, now: compact.now, remaining, refresh: compact.refresh } : null),
    [compact.reading, compact.now, remaining, compact.refresh],
  );
  compactUsageState.useProvide(snapshot);
  const list = useMemo<IslandContribution[]>(() => {
    const rings: IslandContribution[] = shown.map((provider) => ({ kind: "hint" as const, key: usageHint(provider) }));
    if (showsWorkbuddyItem(raw)) {
      rings.push({ kind: "hint", key: WORKBUDDY_HINT });
    }
    if (rings.length === 0 && needsHoverOnlyGauge(raw)) {
      rings.push({ kind: "hint", key: HOVER_ONLY_HINT });
    }
    if (compact.reading) {
      rings.push({ kind: "hint", key: COMPACT_USAGE_BAR_HINT });
    }
    return rings;
  }, [raw, shown, compact.reading]);
  useIslandContributions(OWNER, "claude-usage.rings", list);
  useIslandAction(OPEN_USAGE_SETTINGS_ACTION, () => openSettings("agentRings"));
  return null;
}

runnerSlot.add({ id: "claude-usage.rings", component: UsageRings }, OWNER);
