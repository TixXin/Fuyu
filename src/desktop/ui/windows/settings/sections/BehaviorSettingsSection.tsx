import type { ReactNode } from "react";
import { LOCALE_CODES, LOCALE_LABELS, isLocaleCode, useErrorText, useTranslation, type LocaleCode } from "../../../i18n";
import { isMacOS, useDevBuild } from "../../../lib/platform";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { TrayCardLayoutRow } from "./TrayCardLayoutRow";
import { TrayPluginCardRows } from "./TrayPluginCardRows";

const LOCALE_OPTIONS = LOCALE_CODES.map((code) => ({ value: code, label: LOCALE_LABELS[code] }));

export function BehaviorSettingsSection({
  launchAtStartup,
  launchAtStartupError = null,
  trayIconVisible,
  trayIconLocked = false,
  locale,
  layoutSwitch,
  onLaunchAtStartupChange,
  onTrayIconVisibleChange,
  onLocaleChange,
}: {
  launchAtStartup: boolean;
  launchAtStartupError?: unknown;
  trayIconVisible: boolean;
  trayIconLocked?: boolean;
  locale: LocaleCode;
  layoutSwitch?: ReactNode;
  onLaunchAtStartupChange: (enabled: boolean) => void;
  onTrayIconVisibleChange: (visible: boolean) => void;
  onLocaleChange: (locale: LocaleCode) => void;
}) {
  const t = useTranslation();
  const devBuild = useDevBuild();
  const errorText = useErrorText();
  return (
    <SettingsGroup title={t.settings.behavior.title}>
      <SettingsToggleRow
        title={isMacOS ? t.settings.layout.launchAtStartupMac : t.settings.layout.launchAtStartup}
        description={devBuild ? t.settings.devBuild.launchAtStartupOff : launchAtStartupError === null ? undefined : errorText(launchAtStartupError)}
        checked={launchAtStartup}
        disabled={devBuild}
        onChange={onLaunchAtStartupChange}
      />
      <SettingsToggleRow
        title={isMacOS ? t.settings.layout.trayIconMac : t.settings.layout.trayIcon}
        description={trayIconLocked ? t.settings.desktopForms.trayLocked : trayIconVisible ? undefined : isMacOS ? t.settings.layout.trayIconHiddenHintMac : t.settings.layout.trayIconHiddenHint}
        checked={trayIconVisible}
        disabled={trayIconLocked}
        onChange={onTrayIconVisibleChange}
      />
      <TrayCardLayoutRow trayIconVisible={trayIconVisible} />
      <TrayPluginCardRows trayIconVisible={trayIconVisible} />
      <SettingsRow
        title={t.settings.language.label}
        control={
          <SettingsSelect
            value={locale}
            options={LOCALE_OPTIONS}
            ariaLabel={t.settings.language.label}
            onChange={(next) => {
              if (isLocaleCode(next)) onLocaleChange(next);
            }}
          />
        }
      />
      {layoutSwitch ? <SettingsRow title={t.settings.islandFirst.layout.row} since="off" hint={t.settings.islandFirst.layout.menuHint} control={layoutSwitch} /> : null}
    </SettingsGroup>
  );
}
