import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "../../../i18n";
import { builtinPlugins, subscribeBuiltinPlugins } from "../../plugin-kernel/builtinSwitches";
import { defineSlot, type IslandCollapsedMeta, type SlotInput } from "../../plugin-kernel/slots";
import { useBuiltinConfig } from "../../plugin-kernel/useBuiltinPlugins";
import { ClaudeUsageGauge } from "../ClaudeUsageGauge";
import { CompactUsageBar } from "../CompactUsageBar";
import { HoverOnlyUsageGauge } from "../HoverOnlyUsageGauge";
import {
  COMPACT_USAGE_BAR_HINT,
  COMPACT_USAGE_BAR_ITEM_ID,
  COMPACT_USAGE_BAR_WIDTH,
} from "../compactBar";
import {
  CLAUDE_USAGE_GAUGE_WIDTH,
  HOVER_ONLY_HINT,
  HOVER_ONLY_ITEM_ID,
  hoverProviderLines,
  shownHoverProviders,
  USAGE_PROVIDERS,
  usageHint,
  usageItemId,
  WORKBUDDY_HINT,
  WORKBUDDY_PROVIDER,
  type UsageProvider,
} from "../usageRing";
import { useHoverUsages } from "../useHoverUsages";
import { activeUsageGaugeIds } from "../usageConfig";
import { useUsageConfig } from "../useUsageConfig";
import { compactUsageState } from "./compactState";
import { OWNER } from "./owner.ts";

type GaugeContext = {
  hints: ReadonlySet<string>;
  listenIslandHover: (handler: (inside: boolean) => void) => Promise<() => void>;
};

const gaugeSlot = defineSlot<GaugeContext, IslandCollapsedMeta<GaugeContext>>("island.collapsed/v1");

function useHovered(listenIslandHover: GaugeContext["listenIslandHover"]) {
  const [hovered, setHovered] = useState(true);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listenIslandHover(setHovered)
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => console.error("Failed to listen for island hover", error));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [listenIslandHover]);
  return hovered;
}

function UsageGaugeSlot({ provider, listenIslandHover }: { provider: UsageProvider; listenIslandHover: GaugeContext["listenIslandHover"] }) {
  const t = useTranslation();
  const hovered = useHovered(listenIslandHover);
  const raw = useBuiltinConfig(OWNER);
  const [{ show }] = useUsageConfig();
  const hoverProviders = useMemo(() => shownHoverProviders(raw).filter((hp) => hp.id !== "workbuddy"), [raw]);
  const { items, now, refresh, askBalance } = useHoverUsages(hoverProviders);
  const extraLines = useMemo(
    () => hoverProviders.flatMap((hp) => hoverProviderLines(items[hp.id], hp, now, t.claudeUsage)),
    [hoverProviders, items, now, t],
  );
  return (
    <ClaudeUsageGauge
      provider={provider}
      islandHovered={hovered}
      showRemaining={show === "remaining"}
      extraLines={extraLines}
      onRefreshExtra={hoverProviders.length > 0 ? refresh : undefined}
      onOpen={askBalance}
    />
  );
}

function HoverOnlyGaugeSlot({ listenIslandHover }: GaugeContext) {
  const hovered = useHovered(listenIslandHover);
  const raw = useBuiltinConfig(OWNER);
  const hoverProviders = useMemo(() => shownHoverProviders(raw).filter((hp) => hp.id !== "workbuddy"), [raw]);
  return <HoverOnlyUsageGauge providers={hoverProviders} islandHovered={hovered} />;
}

const WORKBUDDY_PROVIDERS = [WORKBUDDY_PROVIDER] as const;

function WorkbuddyGaugeSlot({ listenIslandHover }: GaugeContext) {
  const hovered = useHovered(listenIslandHover);
  return <HoverOnlyUsageGauge providers={WORKBUDDY_PROVIDERS} islandHovered={hovered} dataProvider="workbuddy" accentColor={WORKBUDDY_PROVIDER.color} />;
}

function CompactUsageBarSlot({ listenIslandHover }: GaugeContext) {
  const hovered = useHovered(listenIslandHover);
  const snapshot = compactUsageState.use();
  if (!snapshot) return null;
  return (
    <CompactUsageBar
      reading={snapshot.reading}
      now={snapshot.now}
      islandHovered={hovered}
      showRemaining={snapshot.remaining}
      onRefresh={snapshot.refresh}
    />
  );
}

function usageGauge(provider: UsageProvider) {
  return function UsageGauge({ listenIslandHover }: GaugeContext) {
    return <UsageGaugeSlot provider={provider} listenIslandHover={listenIslandHover} />;
  };
}

const GAUGE_ITEMS = new Map<string, SlotInput<GaugeContext, IslandCollapsedMeta<GaugeContext>>>([
  ...USAGE_PROVIDERS.map((provider): [string, SlotInput<GaugeContext, IslandCollapsedMeta<GaugeContext>>] => [
    usageItemId(provider),
    {
      id: usageItemId(provider),
      order: 70,
      group: "gauges",
      width: CLAUDE_USAGE_GAUGE_WIDTH,
      hideable: true,
      label: (t) => t.settings.collapsedItems.item.usage(provider.name),
      shown: ({ hints }) => hints.has(usageHint(provider)),
      component: usageGauge(provider),
    },
  ]),
  [
    "usage:workbuddy",
    {
      id: "usage:workbuddy",
      order: 70,
      group: "gauges",
      width: CLAUDE_USAGE_GAUGE_WIDTH,
      hideable: true,
      label: (t) => t.settings.collapsedItems.item.usage(WORKBUDDY_PROVIDER.name),
      shown: ({ hints }) => hints.has(WORKBUDDY_HINT),
      component: WorkbuddyGaugeSlot,
    },
  ],
  [
    HOVER_ONLY_ITEM_ID,
    {
      id: HOVER_ONLY_ITEM_ID,
      order: 70,
      group: "gauges",
      width: CLAUDE_USAGE_GAUGE_WIDTH,
      hideable: true,
      label: (t) => t.settings.collapsedItems.item.usage(t.claudeUsage.hoverOnlyItemName),
      shown: ({ hints }) => hints.has(HOVER_ONLY_HINT),
      component: HoverOnlyGaugeSlot,
    },
  ],
  [
    COMPACT_USAGE_BAR_ITEM_ID,
    {
      id: COMPACT_USAGE_BAR_ITEM_ID,
      order: 71,
      group: "gauges",
      width: COMPACT_USAGE_BAR_WIDTH,
      hideable: true,
      label: (t) => t.settings.collapsedItems.item.usage(t.claudeUsage.compactBarItemName),
      shown: ({ hints }) => hints.has(COMPACT_USAGE_BAR_HINT),
      component: CompactUsageBarSlot,
    },
  ],
]);

const registeredGauges = new Map<string, () => void>();

function syncGaugeRegistrations(raw: Readonly<Record<string, unknown>>) {
  const wanted = new Set(activeUsageGaugeIds(raw));
  for (const [id, remove] of registeredGauges) {
    if (!wanted.has(id)) {
      remove();
      registeredGauges.delete(id);
    }
  }
  for (const id of wanted) {
    if (registeredGauges.has(id)) continue;
    const item = GAUGE_ITEMS.get(id);
    if (item) registeredGauges.set(id, gaugeSlot.add(item, OWNER));
  }
}

function configFrom(plugins: ReturnType<typeof builtinPlugins>): Readonly<Record<string, unknown>> {
  return plugins?.find((plugin) => plugin.id === OWNER)?.config ?? {};
}

syncGaugeRegistrations(configFrom(builtinPlugins()));
subscribeBuiltinPlugins((plugins) => syncGaugeRegistrations(configFrom(plugins)));
