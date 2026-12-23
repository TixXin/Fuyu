import type { MonitorSample, Platform } from "../protocol.ts";
import type { CpuReading } from "./cpu.ts";
import type { Readings } from "./readings.ts";

export interface SystemInfo {
  uptimeSec: number;
  hostname: string;
  arch: string;
}

export interface SampleParts {
  takenAt: number;
  platform: Platform;
  cpu: CpuReading;
  memory: { totalBytes: number; freeBytes: number };
  usedFromSource: number | null;
  info: SystemInfo;
  readings: Readings;
}

export function sampleFrom({ takenAt, platform, cpu, memory, usedFromSource, info, readings }: SampleParts): MonitorSample {
  const total = Math.max(0, memory.totalBytes);
  const used = Math.max(0, Math.min(total, usedFromSource ?? total - Math.max(0, memory.freeBytes)));
  return {
    takenAt,
    platform,
    cpuPercent: cpu.percent,
    cores: cpu.cores,
    cpuModel: cpu.model,
    memoryUsedBytes: used,
    memoryTotalBytes: total,
    memoryPercent: total > 0 ? Math.round((used / total) * 1000) / 10 : 0,
    uptimeSec: info.uptimeSec,
    hostname: info.hostname,
    arch: info.arch,
    ...readings,
  };
}
