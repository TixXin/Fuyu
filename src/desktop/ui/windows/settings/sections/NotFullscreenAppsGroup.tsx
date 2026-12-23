import { X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { addNotFullscreenApp, type NotFullscreenApp } from "../../../lib/settings/notFullscreenApps";
import { getRunningApps } from "../api";
import { AppPickerRows } from "./AppPickerRows";
import "./GameModeAppsGroup.css";

export function NotFullscreenAppsGroup({ apps, onChange }: { apps: readonly NotFullscreenApp[]; onChange: (apps: NotFullscreenApp[]) => void }) {
  const { apps: shared, notFullscreen: text } = useTranslation().settings.gameMode;

  return (
    <SettingsGroup title={text.title} hint={text.titleHint} footer={<SettingsFootnote text={text.hint} />}>
      {apps.length === 0 ? <SettingsRow title={text.empty} searchable={false} className="game-apps__empty" /> : null}
      {apps.map((app) => (
        <SettingsRow
          key={app.process}
          searchable={false}
          title={app.name}
          description={app.name === app.process ? undefined : app.process}
          control={
            <span className="game-apps__controls" data-not-fullscreen-app={app.process}>
              <button className="game-apps__icon" type="button" aria-label={shared.remove(app.name)} title={shared.remove(app.name)} onClick={() => onChange(apps.filter((item) => item.process !== app.process))}>
                <X size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            </span>
          }
        />
      ))}
      <AppPickerRows
        id="not-fullscreen-app"
        text={{ ...shared, offered: text.running, offeredHint: text.runningHint, offeredEmpty: text.runningEmpty, manual: text.manual }}
        listed={apps}
        read={getRunningApps}
        onAdd={(process, name) => onChange(addNotFullscreenApp(apps, process, name))}
      />
    </SettingsGroup>
  );
}
