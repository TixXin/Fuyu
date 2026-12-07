import type { Dispatch, SetStateAction } from "react";
import { SettingsRow } from "../../components/settings/SettingsRow";
import { SettingsSwitch } from "../../components/settings/SettingsSwitch";
import { useTranslation } from "../../i18n";
import { isProviderEnabled, toggleProviderEnabled } from "../../lib/ai-services/profiles";
import type { TranslationProvider } from "../../lib/ai-services/providers";
import type { TranslationSettings } from "../../lib/ai-services/storage";

export function AiProviderTogglesRow({
  options,
  settings,
  setSettings,
  onChanged,
}: {
  options: readonly { value: TranslationProvider; label: string }[];
  settings: TranslationSettings;
  setSettings: Dispatch<SetStateAction<TranslationSettings>>;
  onChanged: () => void;
}) {
  const text = useTranslation().translator.providerSwitches;
  const availableProviders = options.map((option) => option.value);
  const enabledCount = availableProviders.filter((id) => isProviderEnabled(settings, id)).length;

  return (
    <SettingsRow since="off" title={text.title} description={text.hint}>
      <div className="ai-provider-toggles" role="group" aria-label={text.title}>
        {options.map((option) => {
          const enabled = isProviderEnabled(settings, option.value);
          const locked = enabled && enabledCount <= 1;
          return (
            <div
              key={option.value}
              className={`ai-provider-toggles__item${enabled ? "" : " ai-provider-toggles__item--off"}`}
              data-provider-toggle={option.value}
              title={locked ? text.keepOneHint : undefined}
            >
              <span className="ai-provider-toggles__label">{option.label}</span>
              <SettingsSwitch
                id={`ai-provider-switch-${option.value}`}
                checked={enabled}
                disabled={locked}
                ariaLabel={text.toggleLabel(option.label)}
                onChange={(next) => {
                  setSettings((current) => toggleProviderEnabled(current, option.value, next, availableProviders));
                  onChanged();
                }}
              />
            </div>
          );
        })}
      </div>
    </SettingsRow>
  );
}
