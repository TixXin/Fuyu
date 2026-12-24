import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { dockIslandTo, type IslandDockTarget } from "../../../lib/settings/api";
import { DEFAULT_SETTINGS } from "../../../lib/settings/settings";
import { MAX_SIDE_HEIGHT, MIN_SIDE_HEIGHT } from "../../../lib/settings/settingsLimits";
import type { IslandSettings, SideHeightMode, TaskbarLook } from "../../../lib/settings/types";
import { requestIslandPositionReset } from "../storage";
import { useIslandDock } from "./useIslandDock";

const EDGES = ["top", "bottom", "left", "right"] as const satisfies readonly IslandDockTarget[];

function dockTo(target: IslandDockTarget) {
  if (target === "top") requestIslandPositionReset();
  else void dockIslandTo(target).catch((error) => console.error("Failed to dock the island", error));
}

export function IslandDockRows({ settings, onSettingsChange }: {
  settings: IslandSettings;
  onSettingsChange: (settings: IslandSettings) => void;
}) {
  const t = useTranslation().settings;
  const text = t.position;
  const { target, onTaskbar, taskbar } = useIslandDock();
  const targets: readonly IslandDockTarget[] = taskbar.available ? [...EDGES, "taskbar"] : EDGES;
  const onSide = target === "left" || target === "right";
  const offBar = taskbar.reason ? text.offTaskbar[taskbar.reason] : undefined;
  const onBar = taskbar.iconOnly ? text.taskbarIconOnly : undefined;
  const note = onTaskbar ? (taskbar.placed ? onBar : offBar) : undefined;

  return (
    <>
      <SettingsRow
        title={text.edge}
        control={
          <SettingsSelect<IslandDockTarget>
            value={target}
            options={targets.map((value) => ({ value, label: text.edgeOptions[value] }))}
            ariaLabel={text.edge}
            onChange={dockTo}
          />
        }
        description={note}
      />
      {onTaskbar && (
        <SettingsRow
          indent
          title={text.taskbarLook}
          control={
            <SettingsChoice<TaskbarLook>
              value={settings.taskbarLook}
              options={(["transparent", "theme"] as const).map((value) => ({ value, label: text.taskbarLookOptions[value] }))}
              ariaLabel={text.taskbarLook}
              onChange={(taskbarLook) => onSettingsChange({ ...settings, taskbarLook })}
            />
          }
        />
      )}
      {onSide && (
        <SettingsRow
          indent
          title={text.sideHeight}
          control={
            <SettingsChoice<SideHeightMode>
              value={settings.sideHeightMode}
              options={(["panel", "content", "custom"] as const).map((value) => ({ value, label: text.sideHeightOptions[value] }))}
              ariaLabel={text.sideHeight}
              onChange={(sideHeightMode) => onSettingsChange({ ...settings, sideHeightMode })}
            />
          }
        />
      )}
      {onSide && settings.sideHeightMode === "custom" && (
        <SettingsSliderRow
          indent
          title={text.sideHeightCustom}
          value={settings.sideHeight}
          min={MIN_SIDE_HEIGHT}
          max={MAX_SIDE_HEIGHT}
          step={10}
          format={(value) => `${Math.round(value)} px`}
          defaultValue={DEFAULT_SETTINGS.sideHeight}
          resetLabel={t.layout.resetToDefault}
          onChange={(sideHeight) => onSettingsChange({ ...settings, sideHeight })}
        />
      )}
      {onSide && (
        <SettingsToggleRow
          indent
          title={text.sideMusicCover}
          checked={settings.sideMusicCover}
          onChange={(sideMusicCover) => onSettingsChange({ ...settings, sideMusicCover })}
        />
      )}
    </>
  );
}
