import { SettingsChoice } from "../../../components/settings/SettingsChoice";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../../i18n";
import { islandItemStyleId, islandItemStyles } from "../../plugin-kernel/settingsSlots";
import type { BatteryCollapsedMode } from "../batteryPrefs";
import { CLOCK_CLICK_ACTIONS, CLOCK_DATE_MODES, CLOCK_FORMATS, CLOCK_PERIOD_SIZES, type ClockClickAction, type ClockDateMode, type ClockFormat, type ClockPeriodSize } from "../clockPrefs";
import { useBatteryPrefs } from "../useBatteryPrefs";
import { useClockPrefs } from "../useClockPrefs";
import { BATTERY_ITEM, CLOCK_ITEM } from "./islandState";
import { OWNER } from "./owner.ts";

function BatteryStyleRows() {
  const t = useTranslation().islandWidgets.system.battery;
  const [prefs, setPrefs] = useBatteryPrefs();
  const options: { value: BatteryCollapsedMode; label: string }[] = [
    { value: "percent", label: t.collapsedModes.percent },
    { value: "time", label: t.collapsedModes.time },
  ];

  return (
    <>
      <SettingsRow
        title={t.collapsedMode}
        hint={t.collapsedModeHint}
        control={
          <SettingsChoice<BatteryCollapsedMode>
            value={prefs.collapsedMode}
            options={options}
            ariaLabel={t.collapsedMode}
            onChange={(collapsedMode) => setPrefs({ ...prefs, collapsedMode })}
          />
        }
      />
      <SettingsToggleRow
        title={t.showCurve}
        hint={t.showCurveHint}
        checked={prefs.showCurve}
        onChange={(showCurve) => setPrefs({ ...prefs, showCurve })}
      />
    </>
  );
}

function ClockStyleRows() {
  const t = useTranslation().islandWidgets.system.clock;
  const [prefs, setPrefs] = useClockPrefs();

  return (
    <>
      <SettingsRow
        title={t.format}
        hint={t.formatHint}
        control={
          <SettingsChoice<ClockFormat>
            value={prefs.format}
            options={CLOCK_FORMATS.map((value) => ({ value, label: t.formats[value] }))}
            ariaLabel={t.format}
            onChange={(format) => setPrefs({ ...prefs, format })}
          />
        }
      />
      {prefs.format !== "24h" && (
        <SettingsRow
          title={t.periodSize}
          hint={t.periodSizeHint}
          indent
          control={
            <SettingsChoice<ClockPeriodSize>
              value={prefs.periodSize}
              options={CLOCK_PERIOD_SIZES.map((value) => ({ value, label: t.periodSizes[value] }))}
              ariaLabel={t.periodSize}
              onChange={(periodSize) => setPrefs({ ...prefs, periodSize })}
            />
          }
        />
      )}
      <SettingsToggleRow
        title={t.showSeconds}
        hint={t.showSecondsHint}
        checked={prefs.showSeconds}
        onChange={(showSeconds) => setPrefs({ ...prefs, showSeconds })}
      />
      <SettingsRow
        title={t.dateMode}
        hint={t.dateModeHint}
        control={
          <SettingsChoice<ClockDateMode>
            value={prefs.dateMode}
            options={CLOCK_DATE_MODES.map((value) => ({ value, label: t.dateModes[value] }))}
            ariaLabel={t.dateMode}
            onChange={(dateMode) => setPrefs({ ...prefs, dateMode })}
          />
        }
      />
      <SettingsRow
        title={t.clickAction}
        hint={t.clickActionHint}
        control={
          <SettingsChoice<ClockClickAction>
            value={prefs.clickAction}
            options={CLOCK_CLICK_ACTIONS.map((value) => ({ value, label: t.clickActions[value] }))}
            ariaLabel={t.clickAction}
            onChange={(clickAction) => setPrefs({ ...prefs, clickAction })}
          />
        }
      />
    </>
  );
}

islandItemStyles.add({ id: islandItemStyleId(BATTERY_ITEM), category: "islandLayout", order: 10, component: BatteryStyleRows }, OWNER);
islandItemStyles.add({ id: islandItemStyleId(CLOCK_ITEM), category: "islandLayout", order: 9, component: ClockStyleRows }, OWNER);
