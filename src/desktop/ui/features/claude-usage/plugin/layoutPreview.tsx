import type { CSSProperties } from "react";
import { isBuiltinEnabled } from "../../plugin-kernel/builtinSwitches";
import { registerCollapsedLayoutItems, registerCollapsedPreviewGlyph } from "../../plugin-kernel/layoutPreviewRegistry";
import {
  HOVER_ONLY_ITEM_ID,
  needsHoverOnlyGauge,
  shownUsageProviders,
  showsWorkbuddyItem,
  USAGE_PROVIDERS,
  usageItemId,
  WORKBUDDY_ITEM_ID,
  WORKBUDDY_PROVIDER,
} from "../usageRing";
import { OWNER } from "./owner";

registerCollapsedPreviewGlyph("usage:", (id) => {
  if (!id.startsWith("usage:")) return null;
  const color = id === WORKBUDDY_ITEM_ID
    ? WORKBUDDY_PROVIDER.color
    : USAGE_PROVIDERS.find((provider) => id === `usage:${provider.id}`)?.color ?? "var(--usage-claude)";
  return <span className="island-bar-preview__ring" style={{ "--ring": color } as CSSProperties} />;
});

registerCollapsedLayoutItems(OWNER, ({ plugins, t }) => {
  if (!isBuiltinEnabled(plugins, OWNER)) return [];
  const usageConfig = plugins?.find((plugin) => plugin.id === OWNER)?.config ?? {};
  const text = t.settings.collapsedItems;
  const entries: [string, string][] = [];
  for (const provider of shownUsageProviders(usageConfig)) entries.push([usageItemId(provider), text.item.usage(provider.name)]);
  if (showsWorkbuddyItem(usageConfig)) entries.push([WORKBUDDY_ITEM_ID, text.item.usage(WORKBUDDY_PROVIDER.name)]);
  if (needsHoverOnlyGauge(usageConfig)) entries.push([HOVER_ONLY_ITEM_ID, text.item.usage(t.claudeUsage.hoverOnlyItemName)]);
  return entries;
});
