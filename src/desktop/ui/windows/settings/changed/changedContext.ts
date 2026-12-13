import { createContext, useContext } from "react";
import type { SettingsCategory } from "../categories";
import type { SettingField } from "./field";

export interface ChangedSettingsValue {
  readonly fields: readonly SettingField[];
  readonly recent: readonly SettingField[];
  readonly hidden: ReadonlySet<SettingsCategory>;
  readonly available: (page: SettingsCategory) => boolean;
}

const EMPTY: ChangedSettingsValue = { fields: [], recent: [], hidden: new Set(), available: () => true };

export const ChangedSettingsContext = createContext<ChangedSettingsValue>(EMPTY);

export function useChangedSettingsValue(): ChangedSettingsValue {
  return useContext(ChangedSettingsContext);
}
