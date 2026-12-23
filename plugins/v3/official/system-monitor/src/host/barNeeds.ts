import type { MonitorConfig, MonitorFeatures } from "../protocol.ts";

export function barHasNetwork(config: MonitorConfig, features: MonitorFeatures): boolean {
  return config.showOnBar && config.barNetwork && features.network;
}

export function barHasCells(config: MonitorConfig, features: MonitorFeatures): boolean {
  if (!config.showOnBar) return false;
  return (
    config.barCpu ||
    config.barMemory ||
    (config.barCpuTemperature && features.cpuTemperature) ||
    (config.barGpuTemperature && features.gpuTemperature) ||
    (config.barVram && features.gpu) ||
    (config.barDisk && features.disk) ||
    (config.barBattery && features.battery) ||
    barHasNetwork(config, features)
  );
}
