import { DEFAULT_SETTINGS } from "../../../lib/settings/settings.ts";
import type { IslandSettings } from "../../../lib/settings/types.ts";

export const ISLAND_SIZES = ["small", "standard", "large"] as const;
export type IslandSize = (typeof ISLAND_SIZES)[number];

type Scales = Pick<IslandSettings, "collapsedScale" | "expandedScale">;

export const ISLAND_SIZE_SCALES: Record<IslandSize, Scales> = {
  small: { collapsedScale: 0.88, expandedScale: 0.9 },
  standard: { collapsedScale: DEFAULT_SETTINGS.collapsedScale, expandedScale: DEFAULT_SETTINGS.expandedScale },
  large: { collapsedScale: 1.15, expandedScale: 1.12 },
};

export function islandSizeOf({ collapsedScale, expandedScale }: Scales): IslandSize | "custom" {
  return ISLAND_SIZES.find((size) => ISLAND_SIZE_SCALES[size].collapsedScale === collapsedScale && ISLAND_SIZE_SCALES[size].expandedScale === expandedScale) ?? "custom";
}
