import { useEffect, useState } from "react";
import { getDeviceUse, listenDeviceUseChanged, unwatchDeviceUse, watchDeviceUse, type DeviceUse } from "./api";
import { normalizeDeviceUse, sameDeviceUse } from "./deviceUse";

export const NO_DEVICE_USE: DeviceUse = { camera: [], microphone: [] };

export function useDeviceUse(): DeviceUse {
  const [deviceUse, setDeviceUse] = useState<DeviceUse>(NO_DEVICE_USE);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const apply = (reply: DeviceUse | null | undefined) => {
      const next = normalizeDeviceUse(reply, NO_DEVICE_USE);
      if (!cancelled) setDeviceUse((current) => (sameDeviceUse(current, next) ? current : next));
    };
    const start = async () => {
      try {
        const stop = await listenDeviceUseChanged(apply);
        if (cancelled) {
          stop();
          return;
        }
        unlisten = stop;
        await watchDeviceUse();
        apply(await getDeviceUse());
      } catch (error) {
        console.error("Failed to watch camera and microphone use", error);
      }
    };
    void start();
    return () => {
      cancelled = true;
      unlisten?.();
      void unwatchDeviceUse().catch(() => undefined);
    };
  }, []);

  return deviceUse;
}
