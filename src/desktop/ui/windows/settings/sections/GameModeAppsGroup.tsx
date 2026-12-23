import { X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { addGameModeApp, GAME_MODE_APP_ACTIONS, type GameModeApp } from "../../../lib/settings/gameModeApps";
import { hasAppsToTuck } from "../../../lib/settings/tuckMode";
import { getRecentForegroundApps } from "../api";
import { AppPickerRows } from "./AppPickerRows";
import "./GameModeAppsGroup.css";

const TIMINGS = ["always", "filled"] as const;

export function GameModeAppsGroup({
  apps,
  forTucking = false,
  onTurnTuckingOn,
  onChange,
}: {
  apps: readonly GameModeApp[];
  forTucking?: boolean;
  onTurnTuckingOn?: () => void;
  onChange: (apps: GameModeApp[]) => void;
}) {
  const text = useTranslation().settings.gameMode.apps;
  const update = (process: string, patch: Partial<GameModeApp>) => onChange(apps.map((app) => (app.process === process ? { ...app, ...patch } : app)));
  const remove = (process: string) => onChange(apps.filter((app) => app.process !== process));

  return (
    <SettingsGroup title={forTucking ? text.tuckTitle : text.title} footer={<SettingsFootnote text={forTucking ? text.tuckHint : text.hint} />}>
      {onTurnTuckingOn && hasAppsToTuck(apps) ? (
        <SettingsRow
          title={text.tuckOff}
          description={text.tuckOffHint}
          searchable={false}
          className="game-apps__off"
          control={<SettingsLinkButton onClick={onTurnTuckingOn}>{text.turnOn}</SettingsLinkButton>}
        />
      ) : null}
      {apps.length === 0 ? <SettingsRow title={text.empty} searchable={false} className="game-apps__empty" /> : null}
      {apps.map((app) => (
        <SettingsRow
          key={app.process}
          searchable={false}
          className="game-apps__row"
          title={app.name}
          description={app.name === app.process ? undefined : app.process}
          control={
            <span className="game-apps__controls" data-game-app={app.process}>
              <SettingsSelect
                value={app.action}
                ariaLabel={text.actionLabel(app.name)}
                options={GAME_MODE_APP_ACTIONS.map((action) => ({ value: action, label: text.actions[action] }))}
                onChange={(action) => update(app.process, { action })}
              />
              {app.action === "quiet" ? null : (
                <SettingsSelect
                  value={app.onlyWhenFilled ? "filled" : "always"}
                  ariaLabel={text.timingLabel(app.name)}
                  options={TIMINGS.map((timing) => ({ value: timing, label: text.timings[timing] }))}
                  onChange={(timing) => update(app.process, { onlyWhenFilled: timing === "filled" ? true : undefined })}
                />
              )}
              <button className="game-apps__icon" type="button" aria-label={text.remove(app.name)} title={text.remove(app.name)} onClick={() => remove(app.process)}>
                <X size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            </span>
          }
        />
      ))}
      <AppPickerRows
        id="game-mode-app"
        text={{ ...text, offered: text.recent, offeredHint: text.recentHint, offeredEmpty: text.recentEmpty }}
        listed={apps}
        searchable={!forTucking}
        read={getRecentForegroundApps}
        onAdd={(process, name) => onChange(addGameModeApp(apps, process, name))}
      />
    </SettingsGroup>
  );
}
