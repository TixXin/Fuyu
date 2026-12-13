import { SettingsChoiceCards } from "../../components/settings/SettingsChoiceCards";
import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { useTranslation } from "../../i18n";
import { TIMER_LAYOUTS, type TimerLayout } from "./timerLayout.ts";
import { TimerLayoutGlyph } from "./TimerLayoutGlyph";
import { useTimerConfig } from "./useTimerConfig";

export function TimerLayoutGroup() {
  const text = useTranslation().timer.layout;
  const [config, update] = useTimerConfig();
  return (
    <SettingsGroup>
      <SettingsRow title={text.title} hint={text.hint}>
        <SettingsChoiceCards<TimerLayout>
          value={config.layout}
          ariaLabel={text.title}
          columns={2}
          options={TIMER_LAYOUTS.map((id) => ({ value: id, label: text.options[id].name, hint: text.options[id].hint, art: <TimerLayoutGlyph layout={id} /> }))}
          onChange={(layout) => update("layout", layout)}
        />
      </SettingsRow>
    </SettingsGroup>
  );
}
