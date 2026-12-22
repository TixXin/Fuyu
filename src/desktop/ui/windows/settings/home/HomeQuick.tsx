import { useId, type ReactNode } from "react";
import { Bell, Gamepad2, Languages, MousePointerClick, PanelTopClose, Power, Sparkles, SunMoon, type LucideIcon } from "lucide-react";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSwitch } from "../../../components/settings/SettingsSwitch";
import { LOCALE_CODES, LOCALE_LABELS, isLocaleCode, useErrorText, useTranslation, type LocaleCode } from "../../../i18n";
import { isMacOS, useDevBuild } from "../../../lib/platform";
import { THEME_MODES } from "../../../lib/theme/themeMode";
import type { IslandSettings, ThemeMode } from "../../../lib/settings/types";
import { fieldOf } from "../changed/settingFields";
import { useLaunchAtStartup } from "../useLaunchAtStartup";

const LOCALE_OPTIONS = LOCALE_CODES.map((code) => ({ value: code, label: LOCALE_LABELS[code] }));

const FIELD_TILES = [
  ["expandTrigger", MousePointerClick],
  ["messageNotice", Bell],
  ["appearanceMode", Sparkles],
  ["autoTuck", PanelTopClose],
  ["gameDoNotDisturb", Gamepad2],
] as const satisfies readonly (readonly [keyof IslandSettings, LucideIcon])[];

export function HomeQuick({ settings, locale, onLocaleChange, onChange }: {
  settings: IslandSettings;
  locale: LocaleCode;
  onLocaleChange: (locale: LocaleCode) => void;
  onChange: (patch: Partial<IslandSettings>) => void;
}) {
  const s = useTranslation().settings;
  const text = s.overview;
  const id = useId();
  const devBuild = useDevBuild();
  const errorText = useErrorText();
  const [launchAtStartup, updateLaunchAtStartup, launchAtStartupError] = useLaunchAtStartup();
  return (
    <section className="settings-group">
      <div className="settings-group__header">
        <h2 className="settings-group__title">{text.basicsTitle}</h2>
      </div>
      <div className="settings-overview__quick">
        <Tile icon={SunMoon} label={text.tone} title={text.toneHint}>
          <SettingsChoice<ThemeMode>
            value={settings.themeMode}
            ariaLabel={text.tone}
            options={THEME_MODES.map((mode) => ({ value: mode, label: s.colors.modes[mode] }))}
            onChange={(themeMode) => onChange({ themeMode })}
          />
        </Tile>
        <Tile icon={Languages} label={s.language.label}>
          <SettingsSelect
            value={locale}
            options={LOCALE_OPTIONS}
            ariaLabel={s.language.label}
            onChange={(value) => {
              if (isLocaleCode(value)) onLocaleChange(value);
            }}
          />
        </Tile>
        <Tile icon={Power} labelFor={`${id}-launch`} label={isMacOS ? s.layout.launchAtStartupMac : s.layout.launchAtStartup} title={devBuild ? s.devBuild.launchAtStartupOff : launchAtStartupError === null ? undefined : errorText(launchAtStartupError)}>
          <SettingsSwitch id={`${id}-launch`} checked={launchAtStartup} disabled={devBuild} onChange={updateLaunchAtStartup} />
          {devBuild && <span className="settings-overview__tile-note">{text.launchDevOff}</span>}
        </Tile>
        {FIELD_TILES.map(([key, icon]) => {
          const item = fieldOf(key);
          if (!item) return null;
          const label = key === "messageNotice" ? text.noticeTile : item.title(s);
          const labels = item.choices?.(s);
          const inputId = `${id}-${key}`;
          if (!labels) {
            return (
              <Tile key={key} icon={icon} label={label} labelFor={inputId}>
                <SettingsSwitch id={inputId} checked={Boolean(settings[key])} onChange={(next) => onChange({ [key]: next })} />
              </Tile>
            );
          }
          const options = Object.entries(labels).map(([value, name]) => ({ value, label: name }));
          const Control = options.length > 2 ? SettingsSelect : SettingsChoice;
          return (
            <Tile key={key} icon={icon} label={label}>
              <Control value={String(settings[key])} options={options} ariaLabel={label} onChange={(next: string) => onChange({ [key]: next })} />
            </Tile>
          );
        })}
      </div>
    </section>
  );
}

function Tile({ icon: Icon, label, labelFor, title, children }: { icon: LucideIcon; label: string; labelFor?: string; title?: string; children: ReactNode }) {
  const name = <><Icon size={15} strokeWidth={1.9} aria-hidden="true" />{label}</>;
  return (
    <div className="settings-overview__tile" title={title}>
      {labelFor ? <label className="settings-overview__tile-label" htmlFor={labelFor}>{name}</label> : <span className="settings-overview__tile-label">{name}</span>}
      {children}
    </div>
  );
}
