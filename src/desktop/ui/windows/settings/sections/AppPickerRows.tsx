import { useCallback, useEffect, useState } from "react";
import { Plus, RefreshCw } from "lucide-react";
import { isImeKey } from "../../../lib/imeKey";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { appToAddProblem, findGameModeApp, type AppToAddProblem } from "../../../lib/settings/gameModeApps";
import type { RecentApp } from "../api";
import "./GameModeAppsGroup.css";

export type AppPickerText = {
  offered: string;
  offeredHint: string;
  offeredEmpty: string;
  refresh: string;
  add: (name: string) => string;
  manual: string;
  manualHint: string;
  manualPlaceholder: string;
  problems: Record<AppToAddProblem, string>;
};

export function AppPickerRows({
  id,
  text,
  listed,
  searchable = true,
  read,
  onAdd,
}: {
  id: string;
  text: AppPickerText;
  listed: readonly { process: string }[];
  searchable?: boolean;
  read: () => Promise<RecentApp[]>;
  onAdd: (process: string, name?: string) => void;
}) {
  const [found, setFound] = useState<RecentApp[]>([]);
  const [typed, setTyped] = useState("");
  const [problem, setProblem] = useState<AppToAddProblem | null>(null);
  const refresh = useCallback(() => {
    void read().then((list) => setFound(list ?? [])).catch((error: unknown) => console.error("Failed to read apps to offer", error));
  }, [read]);
  useEffect(refresh, [refresh]);

  const offered = found.filter((app) => !findGameModeApp(listed, app.process));
  const add = (process: string, name?: string) => {
    const found = appToAddProblem(listed, process);
    setProblem(found);
    if (!found) onAdd(process, name);
    return !found;
  };
  const submit = () => {
    if (typed.trim() && add(typed)) setTyped("");
  };

  return (
    <>
      <SettingsRow
        title={text.offered}
        searchable={searchable}
        hint={text.offeredHint}
        control={
          <button className="game-apps__icon" type="button" aria-label={text.refresh} title={text.refresh} onClick={refresh}>
            <RefreshCw size={14} strokeWidth={2} aria-hidden="true" />
          </button>
        }
      >
        <div className="game-apps__recent" data-app-picker={id}>
          {offered.length === 0 ? <span className="game-apps__none">{text.offeredEmpty}</span> : null}
          {offered.map((app) => (
            <button key={app.process} className="game-apps__chip" type="button" title={text.add(app.name)} aria-label={text.add(app.name)} onClick={() => add(app.process, app.name)}>
              <Plus size={12} strokeWidth={2} aria-hidden="true" />
              <span className="game-apps__chip-name">{app.name}</span>
              {app.name === app.process ? null : <span className="game-apps__chip-process">{app.process}</span>}
            </button>
          ))}
        </div>
      </SettingsRow>
      <SettingsRow
        title={text.manual}
        searchable={searchable}
        hint={text.manualHint}
        description={problem ? <span role="alert">{text.problems[problem]}</span> : undefined}
        labelFor={`${id}-input`}
      >
        <SettingsInput
          id={`${id}-input`}
          value={typed}
          placeholder={text.manualPlaceholder}
          aria-invalid={problem ? true : undefined}
          onChange={(event) => {
            setTyped(event.currentTarget.value);
            setProblem(null);
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !isImeKey(event)) submit();
          }}
        />
      </SettingsRow>
    </>
  );
}
