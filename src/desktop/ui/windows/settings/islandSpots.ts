import type { IslandSpot } from "../../components/island-preview/PreviewSpot";
import type { SettingsCategory } from "../../features/plugin-kernel/settingsCategories.ts";
import type { SettingsText } from "../../i18n/sections/settings/index.ts";
import type { IslandSettings } from "../../lib/settings/types.ts";
import { fieldOf } from "./changed/settingFields.ts";

const SPOT_FIELDS: Partial<Record<IslandSpot, keyof IslandSettings>> = {
  light: "darkPulseColor",
  left: "islandForm",
  text: "showCollapsedText",
  right: "islandForm",
  notch: "notchRimIslandStyle",
  bar: "collapsedScale",
  panel: "expandedScale",
};

export function spotTarget(spot: IslandSpot, s: SettingsText): { page: SettingsCategory; title?: string } {
  if (spot === "leftDock") return { page: "sideDocks", title: s.islandPages.sideDocks.zones.left };
  if (spot === "rightDock") return { page: "sideDocks", title: s.islandPages.sideDocks.zones.right };
  const key = SPOT_FIELDS[spot];
  const field = key && fieldOf(key);
  return field ? { page: field.page, title: field.title(s) } : { page: "islandPanel" };
}
