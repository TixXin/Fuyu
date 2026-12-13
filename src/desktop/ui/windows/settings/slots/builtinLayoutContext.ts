import { createContext, useContext } from "react";
import type { IslandSettings } from "../../../lib/settings/types";
import type { SettingsCategory } from "../categories";
import type { FeatureSwitches } from "../useFeatureSwitches";
import type { FoundRow } from "../useFoundRow";
import type { SettingsSwitchMotion } from "../useSettingsPageSwitch";
import type { SettingsWhatsNewView } from "../useSettingsWhatsNew";

export interface BuiltinSettingsLayoutValue {
  readonly settings: IslandSettings;
  readonly hidden: ReadonlySet<SettingsCategory>;
  readonly whatsNew: SettingsWhatsNewView;
  readonly motion: SettingsSwitchMotion;
  readonly found: FoundRow | null;
  readonly switches: FeatureSwitches;
  readonly available: (page: SettingsCategory) => boolean;
  readonly onSettingsChange: (patch: Partial<IslandSettings>) => void;
}

export const BuiltinSettingsLayoutContext = createContext<BuiltinSettingsLayoutValue | null>(null);

export function useBuiltinSettingsLayout(): BuiltinSettingsLayoutValue {
  const value = useContext(BuiltinSettingsLayoutContext);
  if (!value) throw new Error("BuiltinSettingsLayoutContext is missing");
  return value;
}
