import { useEffect, useSyncExternalStore } from "react";
import type { PowerMode } from "../settings/types";
import { getSystemLowPowerMode, listenSystemLowPowerMode, setPowerRuntimeState } from "./api";
import { refreshScheduler, type PowerModeSnapshot } from "./scheduler.ts";

let systemWatchers = 0;
let stopSystemWatch: (() => void) | null = null;

function startSystemLowPowerWatch(): () => void {
  let alive = true;
  let unlisten: (() => void) | null = null;
  void getSystemLowPowerMode()
    .then((lowPower) => {
      if (alive) refreshScheduler.setSystemLowPower(lowPower);
    })
    .catch(() => undefined);
  void listenSystemLowPowerMode((lowPower) => {
    if (alive) refreshScheduler.setSystemLowPower(lowPower);
  })
    .then((stop) => {
      if (alive) unlisten = stop;
      else stop();
    })
    .catch(() => undefined);
  return () => {
    alive = false;
    unlisten?.();
  };
}

export function useSystemLowPowerSync(): void {
  useEffect(() => {
    systemWatchers += 1;
    if (systemWatchers === 1) {
      stopSystemWatch = startSystemLowPowerWatch();
    }
    return () => {
      systemWatchers = Math.max(0, systemWatchers - 1);
      if (systemWatchers === 0) {
        stopSystemWatch?.();
        stopSystemWatch = null;
      }
    };
  }, []);
}

export function usePowerModeSnapshot(): PowerModeSnapshot {
  return useSyncExternalStore(
    refreshScheduler.subscribePowerSnapshot,
    refreshScheduler.getPowerSnapshot,
    refreshScheduler.getPowerSnapshot,
  );
}

export function usePowerMotionAttribute(reduce: boolean): void {
  useEffect(() => {
    if (typeof document === "undefined") return;
    if (reduce) {
      document.documentElement.dataset.powerMotion = "reduce";
    } else {
      delete document.documentElement.dataset.powerMotion;
    }
    return () => {
      delete document.documentElement.dataset.powerMotion;
    };
  }, [reduce]);
}

export function useSettingsPowerMode(userMode: PowerMode): PowerModeSnapshot {
  useSystemLowPowerSync();
  const snapshot = usePowerModeSnapshot();

  useEffect(() => {
    refreshScheduler.setUserPowerMode(userMode);
  }, [userMode]);

  usePowerMotionAttribute(snapshot.effectiveMode === "saver");

  return snapshot;
}

export function useWindowPowerMode(userMode: PowerMode, active: boolean): PowerModeSnapshot {
  useSystemLowPowerSync();
  const snapshot = usePowerModeSnapshot();

  useEffect(() => {
    refreshScheduler.setUserPowerMode(userMode);
  }, [userMode]);

  useEffect(() => {
    refreshScheduler.setIslandActivity(active);
  }, [active]);

  usePowerMotionAttribute(snapshot.effectiveMode === "saver");

  return snapshot;
}

export function useIslandPowerMode(userMode: PowerMode, active: boolean): PowerModeSnapshot {
  const snapshot = useWindowPowerMode(userMode, active);

  useEffect(() => {
    void setPowerRuntimeState(userMode, active).catch(() => undefined);
  }, [userMode, active]);

  return snapshot;
}
