import { useState } from "react";
import { useTranslation } from "../../../i18n";
import type { TuckHold } from "../../../i18n/sections/settings/expand";
import { SettingsAdvanced } from "../../../components/settings/SettingsAdvanced";
import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsMultiChoice } from "../../../components/settings/SettingsMultiChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { DEFAULT_AUTO_TUCK_RETRACT_DELAY_MS, MAX_AUTO_TUCK_RETRACT_DELAY_MS, MIN_AUTO_TUCK_RETRACT_DELAY_MS } from "../../../lib/settings/settings";
import { TUCK_MODES, TUCK_SCENE_KEYS, TUCK_SCENES, tuckModeOf, tuckModePatch, tuckScenePatch, type TuckScene } from "../../../lib/settings/tuckMode";
import type { IslandSettings } from "../../../lib/settings/types";
import { GameModeAppsGroup } from "./GameModeAppsGroup";

const IDLE_SECONDS = [5, 10, 15, 30, 60, 120, 300, 600];
const HOLDS = ["todo", "agent", "music", "messages"] as const satisfies readonly TuckHold[];
const HOLD_KEYS = {
  todo: "autoTuckHoldTodo",
  agent: "autoTuckHoldAgent",
  music: "autoTuckHoldMusic",
  messages: "autoTuckHoldMessages",
} as const satisfies Record<TuckHold, keyof IslandSettings>;

export function TuckWhenGroups({ settings, onSettingsChange }: { settings: IslandSettings; onSettingsChange: (settings: IslandSettings) => void }) {
  const { layout, expand, gameMode } = useTranslation().settings;
  const [choosing, setChoosing] = useState(false);
  const mode = tuckModeOf(settings);
  const shown = mode === "never" && choosing ? "scenes" : mode;
  const update = (patch: Partial<IslandSettings>) => {
    const next = { ...settings, ...patch };
    if (shown === "scenes" && tuckModeOf(next) === "never") setChoosing(true);
    onSettingsChange(next);
  };
  const idleLabel = (value: number) => (value >= 60 && value % 60 === 0 ? layout.minutes(value / 60) : layout.seconds(value));
  const idleOptions = [...new Set([...IDLE_SECONDS, settings.autoTuckSeconds])]
    .sort((a, b) => a - b)
    .map((value) => ({ value: String(value), label: idleLabel(value) }));
  const scenes: Record<TuckScene, { title: string; hint: string }> = {
    fullscreen: { title: gameMode.autoTuck, hint: gameMode.autoTuckHint },
    maximized: { title: gameMode.windowTuck.maximized, hint: gameMode.windowTuck.maximizedHint },
    browser: { title: gameMode.windowTuck.browser, hint: gameMode.windowTuck.browserHint },
    apps: { title: gameMode.windowTuck.apps, hint: gameMode.windowTuck.appsHint },
  };

  return (
    <>
      <SettingsGroup title={expand.tuckWhenTitle}>
        <SettingsRow
          className="tuck-settings__mode"
          title={expand.tuckMode}
          hint={expand.tuckModeHint}
          description={expand.tuckModeStatus[mode === "never" && choosing ? "nothing" : shown]}
          control={
            <SettingsChoice
              value={shown}
              options={TUCK_MODES.map((value) => ({ value, label: expand.tuckModes[value] }))}
              ariaLabel={expand.tuckMode}
              onChange={(next) => {
                setChoosing(false);
                if (next !== shown || mode !== shown) onSettingsChange({ ...settings, ...tuckModePatch(settings, next) });
              }}
            />
          }
        />
        {shown === "idle" && (
          <>
            <SettingsRow
              indent
              title={layout.autoTuckSeconds}
              control={
                <SettingsSelect
                  value={String(settings.autoTuckSeconds)}
                  options={idleOptions}
                  ariaLabel={layout.autoTuckSeconds}
                  onChange={(value) => update({ autoTuckSeconds: Number(value) })}
                />
              }
            />
            <SettingsRow indent className="tuck-settings__holds" title={expand.holds} hint={expand.holdsHint}>
              <SettingsMultiChoice<TuckHold>
                values={HOLDS.filter((hold) => settings[HOLD_KEYS[hold]])}
                options={HOLDS.map((value) => ({ value, label: expand.holdChips[value] }))}
                ariaLabel={expand.holds}
                onToggle={(hold, selected) => update({ [HOLD_KEYS[hold]]: selected } as Partial<IslandSettings>)}
              />
            </SettingsRow>
            <SettingsAdvanced indent>
              <SettingsToggleRow
                indent
                title={layout.autoTuckRetract}
                checked={settings.autoTuckRetract}
                onChange={(autoTuckRetract) => update({ autoTuckRetract })}
              />
              {settings.autoTuckRetract && (
                <SettingsSliderRow
                  indent
                  title={layout.autoTuckRetractDelay}
                  value={settings.autoTuckRetractDelayMs}
                  min={MIN_AUTO_TUCK_RETRACT_DELAY_MS}
                  max={MAX_AUTO_TUCK_RETRACT_DELAY_MS}
                  step={100}
                  format={(ms) => layout.seconds(Number((ms / 1000).toFixed(2)))}
                  defaultValue={DEFAULT_AUTO_TUCK_RETRACT_DELAY_MS}
                  resetLabel={layout.resetToDefault}
                  onChange={(autoTuckRetractDelayMs) => update({ autoTuckRetractDelayMs })}
                />
              )}
            </SettingsAdvanced>
            <SettingsRow searchable={false} className="tuck-settings__scenes-title" title={expand.tuckScenesToo} />
          </>
        )}
        {shown !== "never" && TUCK_SCENES.map((scene) => (
          <SettingsToggleRow
            key={scene}
            indent
            since="off"
            title={scenes[scene].title}
            hint={scenes[scene].hint}
            checked={settings[TUCK_SCENE_KEYS[scene]]}
            onChange={(on) => update(tuckScenePatch(settings, scene, on))}
          />
        ))}
      </SettingsGroup>
      {shown !== "never" && settings.appAutoTuck && (
        <GameModeAppsGroup forTucking apps={settings.gameModeApps} onChange={(gameModeApps) => update({ gameModeApps })} />
      )}
    </>
  );
}
