import { useCallback, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import type { SettingsCategory } from "../categories";
import type { ChangedSettingsValue } from "./changedContext";
import { changedFields, touchedFields, type SettingField } from "./field";
import { loadRecentSettings, saveRecentSettings, withRecent } from "./recentSettings";
import { SETTING_FIELDS } from "./settingFields";

type SetSettings = Dispatch<SetStateAction<IslandSettings>>;

export function useRecentSettings(setSettings: SetSettings): readonly [readonly SettingField[], SetSettings] {
  const [recent, setRecent] = useState<readonly SettingField[]>(() => loadRecentSettings(SETTING_FIELDS));
  const latest = useRef(recent);
  const change = useCallback<SetSettings>(
    (action) => {
      let touched: SettingField[] = [];
      setSettings((current) => {
        const next = typeof action === "function" ? action(current) : action;
        touched = touchedFields(SETTING_FIELDS, current, next);
        return next;
      });
      const next = withRecent(latest.current, touched);
      if (next === latest.current) return;
      latest.current = next;
      saveRecentSettings(next);
      setRecent(next);
    },
    [setSettings],
  );
  return [recent, change];
}

export function useChangedSettings({ settings, recent, page, hidden, available }: {
  settings: IslandSettings;
  recent: readonly SettingField[];
  page: SettingsCategory | null;
  hidden: ReadonlySet<SettingsCategory>;
  available: (page: SettingsCategory) => boolean;
}): { value: ChangedSettingsValue; rows: ReadonlySet<string> } {
  const s = useTranslation().settings;
  const value = useMemo<ChangedSettingsValue>(() => {
    const usable = (item: SettingField) => available(item.page) && !hidden.has(item.page);
    return { fields: changedFields(SETTING_FIELDS, settings).filter(usable), recent: recent.filter(usable), hidden, available };
  }, [available, hidden, recent, settings]);
  const rows = useMemo(() => new Set(value.fields.filter((item) => item.page === page).map((item) => item.title(s))), [page, s, value.fields]);
  return { value, rows };
}
