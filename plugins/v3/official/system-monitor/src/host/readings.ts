import type {
  BatteryReading,
  DiskReading,
  GpuReading,
  MonitorFeatures,
  NetworkReading,
  ProgramsReading,
  Reading,
} from "../protocol.ts";
import { PENDING, UNSUPPORTED } from "./source.ts";

export interface Readings {
  cpuTemperatureC: Reading<number>;
  gpu: Reading<GpuReading>;
  network: Reading<NetworkReading>;
  battery: Reading<BatteryReading>;
  disk: Reading<DiskReading>;
  programs: Reading<ProgramsReading>;
}

export function freshReadings(features: MonitorFeatures): Readings {
  const start = (supported: boolean) => (supported ? PENDING : UNSUPPORTED);
  return {
    cpuTemperatureC: start(features.cpuTemperature),
    gpu: start(features.gpu),
    network: start(features.network),
    battery: start(features.battery),
    disk: start(features.disk),
    programs: start(features.programs),
  };
}
