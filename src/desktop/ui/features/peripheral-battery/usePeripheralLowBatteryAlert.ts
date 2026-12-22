import { useEffect, useRef, useState } from "react";
import { getPeripheralBatteryRevision, refreshPeripheralBatteries, usePeripheralBatteries } from "./batteryStore";
import { PeripheralLowBatteryMonitor, type PeripheralLowBatteryAlert } from "./lowBatteryMonitor.ts";

export const PERIPHERAL_LOW_BATTERY_ALERT_MS = 3000;

export function usePeripheralLowBatteryAlert({
  enabled,
  threshold,
  show,
}: {
  enabled: boolean;
  threshold: number;
  show: boolean;
}): PeripheralLowBatteryAlert | null {
  const { list, loaded, revision } = usePeripheralBatteries();
  const [queue, setQueue] = useState<readonly PeripheralLowBatteryAlert[]>([]);
  const monitorRef = useRef<PeripheralLowBatteryMonitor | null>(null);
  if (monitorRef.current === null) {
    monitorRef.current = new PeripheralLowBatteryMonitor(
      { enabled: false, threshold },
      getPeripheralBatteryRevision(),
    );
  }
  const wasEnabledRef = useRef(false);

  const enqueue = (alerts: readonly PeripheralLowBatteryAlert[]) => {
    if (alerts.length === 0) return;
    setQueue((current) => [...current, ...alerts]);
  };

  useEffect(() => {
    const alerts = monitorRef.current!.setShown(show, queue.slice(1).map((alert) => alert.id));
    if (show) enqueue(alerts);
    else setQueue((current) => (current.length === 0 ? current : []));
  }, [queue, show]);

  useEffect(() => {
    const monitor = monitorRef.current!;
    if (!enabled) {
      wasEnabledRef.current = false;
      monitor.setPolicy({ enabled: false, threshold }, getPeripheralBatteryRevision());
      setQueue([]);
      return;
    }
    if (!wasEnabledRef.current) {
      wasEnabledRef.current = true;
      monitor.setPolicy({ enabled: true, threshold }, getPeripheralBatteryRevision());
      refreshPeripheralBatteries();
      return;
    }
    enqueue(monitor.setPolicy({ enabled: true, threshold }));
  }, [enabled, threshold]);

  useEffect(() => {
    if (!enabled || !loaded) return;
    enqueue(monitorRef.current!.ingest(list, revision));
  }, [enabled, list, loaded, revision]);

  const active = queue[0] ?? null;

  useEffect(() => {
    if (!active) return;
    const timer = window.setTimeout(() => {
      setQueue((current) => current.slice(1));
    }, PERIPHERAL_LOW_BATTERY_ALERT_MS);
    return () => window.clearTimeout(timer);
  }, [active]);

  return active;
}
