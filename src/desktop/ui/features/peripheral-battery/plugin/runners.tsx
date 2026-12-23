import { isCollapsedItemHidden } from "../../../lib/settings/collapsedItems";
import type { IslandSettings } from "../../../lib/settings/types";
import { useCollapsedPlacements } from "../../../lib/settings/useCollapsedPlacements";
import type { IslandContribution } from "../../plugin-kernel/islandContributions";
import { defineSlot } from "../../plugin-kernel/slots";
import { useIslandContributions } from "../../plugin-kernel/useIslandContributions";
import { lowestBattery } from "../batteryLook";
import { usePeripheralBatteries } from "../batteryStore";
import { usePeripheralLowBatteryAlert } from "../usePeripheralLowBatteryAlert";
import {
  PERIPHERAL_BATTERY_ALERT_ID,
  PERIPHERAL_BATTERY_HINT,
  PERIPHERAL_BATTERY_ITEM,
  peripheralBatteryThresholdState,
  peripheralLowBatteryAlertState,
} from "./islandState";
import { OWNER } from "./owner.ts";

type RunnerProps = {
  mode: string;
  isTucked: boolean;
  quiet: boolean;
  settings: IslandSettings;
};

const runnerSlot = defineSlot<RunnerProps>("island.runner/v1");
const NONE: readonly IslandContribution[] = [];
const CHIP: readonly IslandContribution[] = [{ kind: "hint", key: PERIPHERAL_BATTERY_HINT }];
const LOW_ALERT: readonly IslandContribution[] = [{ kind: "alert", item: PERIPHERAL_BATTERY_ALERT_ID }];

function ChipWatcher() {
  const { list } = usePeripheralBatteries();
  useIslandContributions(OWNER, "peripheral-battery.chip", lowestBattery(list) ? CHIP : NONE);
  return null;
}

function PeripheralBatteryRunner() {
  const { placements } = useCollapsedPlacements();
  const hidden = isCollapsedItemHidden(placements, PERIPHERAL_BATTERY_ITEM);
  return hidden ? null : <ChipWatcher />;
}

function LowBatteryWatcher({ threshold, show }: { threshold: number; show: boolean }) {
  const alert = usePeripheralLowBatteryAlert({ enabled: true, threshold, show });
  peripheralLowBatteryAlertState.useProvide(alert);
  useIslandContributions(OWNER, "peripheral-battery.low-alert", alert ? LOW_ALERT : NONE);
  return null;
}

function PeripheralLowBatteryRunner({ mode, isTucked, quiet, settings }: RunnerProps) {
  peripheralBatteryThresholdState.useProvide(settings.peripheralLowBatteryThreshold);
  if (!settings.peripheralLowBatteryAlert) return null;
  return (
    <LowBatteryWatcher
      threshold={settings.peripheralLowBatteryThreshold}
      show={!quiet && mode === "collapsed" && !isTucked}
    />
  );
}

runnerSlot.add({ id: "peripheral-battery.chip", component: PeripheralBatteryRunner }, OWNER);
runnerSlot.add({ id: "peripheral-battery.low-alert", component: PeripheralLowBatteryRunner }, OWNER);
