import { formatAge } from "../../components/list/formatAgo";
import { useTranslation } from "../../i18n";
import type { PeripheralBattery } from "./api";

export function useBatteryLabel() {
  const t = useTranslation();
  return ({ name, battery, lastSeenMinutes }: PeripheralBattery) => {
    const level = t.islandWidgets.content.peripheralLevel(name, battery);
    if (lastSeenMinutes === undefined) return { last: null, label: level };
    const last = t.islandWidgets.content.peripheralLast(formatAge(lastSeenMinutes * 60_000, t.common.ago));
    return { last, label: `${level} (${last})` };
  };
}
