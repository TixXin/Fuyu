import { BatteryMedium } from "lucide-react";
import { WidgetEmpty, WidgetFrame } from "../../components/island-widget/WidgetFrame";
import { useTranslation } from "../../i18n";
import type { PeripheralBattery } from "./api";
import { BluetoothAccessPrompt } from "./BluetoothAccessPrompt";
import { batteryIcon, isLowBattery } from "./batteryLook";
import { usePeripheralBatteries } from "./batteryStore";
import { peripheralBatteryThresholdState } from "./plugin/islandState";
import { useBatteryLabel } from "./useBatteryLabel";
import "./peripheralBattery.css";

const isStale = (item: PeripheralBattery) => item.lastSeenMinutes !== undefined;
const answeringFirst = (a: PeripheralBattery, b: PeripheralBattery) => Number(isStale(a)) - Number(isStale(b));

export function PeripheralBatteryWidget() {
  const t = useTranslation().islandWidgets;
  const describe = useBatteryLabel();
  const { list, loaded } = usePeripheralBatteries();
  const threshold = peripheralBatteryThresholdState.use();
  return (
    <WidgetFrame icon={BatteryMedium} title={t.widgets.peripherals} className="peripheral-battery">
      {list.length > 0 ? (
        <ul className="peripheral-battery__list" data-tight={(list.length > 2 && list.some(isStale)) || undefined}>
          {[...list].sort(answeringFirst).map((item) => {
            const Icon = batteryIcon(item.kind);
            const { last, label } = describe(item);
            const low = isLowBattery(item.battery, threshold) || undefined;
            return (
              <li key={item.id} className="peripheral-battery__row" title={label} data-low={low} data-stale={last ? true : undefined}>
                <Icon className="peripheral-battery__icon" size={13} strokeWidth={2.2} aria-hidden="true" />
                <span className="peripheral-battery__name">{item.name}</span>
                <span className="peripheral-battery__level">{item.battery}%</span>
                {last ? (
                  <span className="peripheral-battery__last">{last}</span>
                ) : (
                  <span className="peripheral-battery__bar" aria-hidden="true">
                    <b style={{ width: `${item.battery}%` }} />
                  </span>
                )}
              </li>
            );
          })}
        </ul>
      ) : loaded ? (
        <WidgetEmpty>{t.content.noPeripherals}</WidgetEmpty>
      ) : null}
      <BluetoothAccessPrompt />
    </WidgetFrame>
  );
}
