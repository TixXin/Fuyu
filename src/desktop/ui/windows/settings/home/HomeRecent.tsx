import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { useTranslation } from "../../../i18n";
import type { IslandSettings } from "../../../lib/settings/types";
import { useChangedSettingsValue } from "../changed/changedContext";
import { SettingLine } from "../changed/SettingLine";
import type { SettingsCategory } from "../categories";
import { pagePath } from "../pagePath";

export function HomeRecent({ settings, onChange, onOpenRow }: {
  settings: IslandSettings;
  onChange: (patch: Partial<IslandSettings>) => void;
  onOpenRow: (page: SettingsCategory, title: string) => void;
}) {
  const s = useTranslation().settings;
  const { recent } = useChangedSettingsValue();
  if (recent.length === 0) return null;
  return (
    <SettingsGroup title={s.overview.recentTitle}>
      {recent.map((item) => {
        const title = item.title(s);
        return (
          <SettingLine key={item.key} title={title} detail={pagePath(s.categories, item.page)} field={item} settings={settings} onChange={onChange} onLocate={() => onOpenRow(item.page, title)} />
        );
      })}
    </SettingsGroup>
  );
}
