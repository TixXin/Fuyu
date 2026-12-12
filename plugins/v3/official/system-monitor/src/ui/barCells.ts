import { readingValue, type Locale, type MonitorState } from "../protocol.ts";
import { TEXT, formatBarRate, formatBytes, formatRate, formatShortBytes } from "../text.ts";
import { THRESHOLDS, levelOf, type Level } from "./thresholds.ts";

export interface BarCell {
  key: string;
  value: string;
  label: string;
  title: string;
  level: Level;
  rates?: { down: string; up: string };
}

export function barCells(state: MonitorState, locale: Locale): BarCell[] {
  const copy = TEXT[locale];
  const { config, sample, features } = state;
  if (!config.showOnBar || !sample) return [];
  const cells: BarCell[] = [];
  if (config.barCpu) {
    cells.push({
      key: "cpu",
      value: `${Math.round(sample.cpuPercent)}%`,
      label: copy.barCpuShort,
      title: `CPU ${sample.cpuPercent.toFixed(1)}%`,
      level: levelOf(sample.cpuPercent, THRESHOLDS.cpu),
    });
  }
  if (config.barMemory) {
    cells.push({
      key: "memory",
      value: `${Math.round(sample.memoryPercent)}%`,
      label: copy.barMemShort,
      title: `${copy.memory} ${formatBytes(sample.memoryUsedBytes)} / ${formatBytes(sample.memoryTotalBytes)}`,
      level: levelOf(sample.memoryPercent, THRESHOLDS.memory),
    });
  }
  const cpuTemperature = readingValue(sample.cpuTemperatureC);
  if (config.barCpuTemperature && features.cpuTemperature && cpuTemperature !== null) {
    cells.push({
      key: "cpu-temperature",
      value: `${Math.round(cpuTemperature)}°`,
      label: copy.barCpuShort,
      title: `${copy.barCpuTempTitle} ${Math.round(cpuTemperature)}°C`,
      level: levelOf(cpuTemperature, THRESHOLDS.cpuTemperature),
    });
  }
  const gpuTemperature = readingValue(sample.gpu)?.temperatureC ?? null;
  if (config.barGpuTemperature && features.gpuTemperature && gpuTemperature !== null) {
    cells.push({
      key: "gpu-temperature",
      value: `${Math.round(gpuTemperature)}°`,
      label: copy.barGpuShort,
      title: `${copy.barGpuTempTitle} ${Math.round(gpuTemperature)}°C`,
      level: levelOf(gpuTemperature, THRESHOLDS.gpuTemperature),
    });
  }
  const gpu = readingValue(sample.gpu);
  const vramUsed = gpu?.memoryUsedBytes ?? null;
  if (config.barVram && features.gpu && gpu && vramUsed !== null) {
    const total = gpu.memoryTotalBytes;
    cells.push({
      key: "vram",
      value: formatShortBytes(vramUsed),
      label: gpu.memoryShared ? copy.barGpuShort : copy.barVramShort,
      title: `${gpu.memoryShared ? copy.sharedMemory : copy.vram} ${formatBytes(vramUsed)}${total ? ` / ${formatBytes(total)}` : ""}`,
      level: total ? levelOf((vramUsed / total) * 100, THRESHOLDS.memory) : "normal",
    });
  }
  const network = readingValue(sample.network);
  if (config.barNetwork && features.network && network !== null) {
    const rates = {
      down: formatBarRate(network.downBytesPerSec),
      up: formatBarRate(network.upBytesPerSec),
    };
    cells.push({
      key: "network",
      value: `↓${rates.down} ↑${rates.up}`,
      label: "",
      title: `${copy.download} ${formatRate(network.downBytesPerSec)} · ${copy.upload} ${formatRate(network.upBytesPerSec)}`,
      level: "normal",
      rates,
    });
  }
  return cells;
}
