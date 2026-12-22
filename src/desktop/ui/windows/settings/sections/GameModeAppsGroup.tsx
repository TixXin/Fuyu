import { useCallback, useEffect, useState } from "react";
import { Plus, RefreshCw, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { isImeKey } from "../../../lib/imeKey";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { addGameModeApp, findGameModeApp, GAME_MODE_APP_ACTIONS, processKey, type GameModeApp } from "../../../lib/settings/gameModeApps";
import { getRecentForegroundApps, type RecentApp } from "../api";
import "./GameModeAppsGroup.css";

export function GameModeAppsGroup({ apps, onChange }: { apps: readonly GameModeApp[]; onChange: (apps: GameModeApp[]) => void }) {
  const text = useTranslation().settings.gameMode.apps;
  const [recent, setRecent] = useState<RecentApp[]>([]);
  const [typed, setTyped] = useState("");
  const refresh = useCallback(() => {
    void getRecentForegroundApps().then((list) => setRecent(list ?? [])).catch((error: unknown) => console.error("Failed to read recent apps", error));
  }, []);
  useEffect(refresh, [refresh]);

  const offered = recent.filter((app) => !findGameModeApp(apps, app.process));
  const add = (process: string, name?: string) => onChange(addGameModeApp(apps, process, name));
  const update = (process: string, patch: Partial<GameModeApp>) => onChange(apps.map((app) => (app.process === process ? { ...app, ...patch } : app)));
  const remove = (process: string) => onChange(apps.filter((app) => app.process !== process));
  const submit = () => {
    if (!processKey(typed)) return;
    add(typed.trim());
    setTyped("");
  };

  return (
    <SettingsGroup title={text.title} footer={<SettingsFootnote text={text.hint} />}>
      {apps.length === 0 ? <SettingsRow title={text.empty} searchable={false} className="game-apps__empty" /> : null}
      {apps.map((app) => (
        <SettingsRow
          key={app.process}
          searchable={false}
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
              <button className="game-apps__icon" type="button" aria-label={text.remove(app.name)} title={text.remove(app.name)} onClick={() => remove(app.process)}>
                <X size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            </span>
          }
        />
      ))}
      <SettingsRow
        title={text.recent}
        hint={text.recentHint}
        control={
          <button className="game-apps__icon" type="button" aria-label={text.refresh} title={text.refresh} onClick={refresh}>
            <RefreshCw size={14} strokeWidth={2} aria-hidden="true" />
          </button>
        }
      >
        <div className="game-apps__recent" data-game-apps-recent>
          {offered.length === 0 ? <span className="game-apps__none">{text.recentEmpty}</span> : null}
          {offered.map((app) => (
            <button key={app.process} className="game-apps__chip" type="button" title={text.add(app.name)} aria-label={text.add(app.name)} onClick={() => add(app.process, app.name)}>
              <Plus size={12} strokeWidth={2} aria-hidden="true" />
              <span className="game-apps__chip-name">{app.name}</span>
              {app.name === app.process ? null : <span className="game-apps__chip-process">{app.process}</span>}
            </button>
          ))}
        </div>
      </SettingsRow>
      <SettingsRow title={text.manual} hint={text.manualHint} labelFor="game-mode-app-input">
        <SettingsInput
          id="game-mode-app-input"
          value={typed}
          placeholder={text.manualPlaceholder}
          onChange={(event) => setTyped(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !isImeKey(event)) submit();
          }}
        />
      </SettingsRow>
    </SettingsGroup>
  );
}
