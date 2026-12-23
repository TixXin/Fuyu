import { statfs as nodeStatfs } from "node:fs";
import type { GpuReading, Reading } from "../../protocol.ts";
import { isMissing, type Exec } from "../exec.ts";
import { rankPrograms } from "../programs.ts";
import { NetworkMeter } from "../rates.ts";
import { ABSENT, PENDING, failed, ok, type Source } from "../source.ts";
import type { PowerShellHelper } from "./helper.ts";
import { NativeStats, type ReadStats } from "../nativeStats.ts";
import { ThermalZoneGuard, type FixedZoneStore } from "./thermalZone.ts";
import { encodeUtf8Base64 } from "./helperScript.ts";
import {
  parseBattery,
  parseCpuSensor,
  parseGpuEngines,
  parseNetCounters,
  parseNvidiaSmi,
  parseProcesses,
  parseStatfs,
  parseThermal,
  systemDriveFromEnv,
  type ProcessTimes,
  type SmiGpu,
  type StatFsLike,
} from "./parse.ts";

export const NVIDIA_SMI: readonly [string, readonly string[]] = [
  "nvidia-smi",
  [
    "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw",
    "--format=csv,noheader,nounits",
  ],
];

export const SMI_RETRY_MS = 5 * 60_000;

export interface WindowsSourceDeps {
  exec: Exec;
  helper: PowerShellHelper;
  now(): number;
  cores(): number;
  readStats?: ReadStats | null;
  zoneStore?: FixedZoneStore;
  statfs?: (path: string) => Promise<StatFsLike>;
  systemDrive?: () => string;
}

function defaultStatfs(path: string): Promise<StatFsLike> {
  return new Promise((resolve, reject) => {
    nodeStatfs(path, (error, stats) => {
      if (error) reject(error);
      else resolve(stats);
    });
  });
}

export function createWindowsSource({
  exec,
  helper,
  now,
  cores,
  readStats = null,
  zoneStore,
  statfs = defaultStatfs,
  systemDrive = systemDriveFromEnv,
}: WindowsSourceDeps): Source {
  const network = new NetworkMeter();
  const native = readStats ? new NativeStats(readStats) : null;
  let processes: ProcessTimes | null = null;
  let smiMissingUntil = 0;
  const zone = new ThermalZoneGuard(zoneStore);

  async function readSmi(): Promise<SmiGpu | null> {
    if (now() < smiMissingUntil) return null;
    try {
      return parseNvidiaSmi(await exec.run(NVIDIA_SMI[0], NVIDIA_SMI[1], { timeoutMs: 4000 }));
    } catch (error) {
      if (isMissing(error)) smiMissingUntil = now() + SMI_RETRY_MS;
      return null;
    }
  }

  async function engineCounters(): Promise<{ engines: ReturnType<typeof parseGpuEngines>; error: unknown }> {
    try {
      return { engines: parseGpuEngines(await helper.request("gpu")), error: null };
    } catch (error) {
      return { engines: null, error };
    }
  }

  async function gpu(detail: boolean, memory: boolean): Promise<Reading<GpuReading>> {
    const smiTask = readSmi();
    let { engines, error: engineError } = detail ? await engineCounters() : { engines: null, error: null };
    const smi = await smiTask;
    if (!detail && memory && smi?.memoryUsedBytes == null) ({ engines, error: engineError } = await engineCounters());
    const counters = engines && engines !== "pending" ? engines : null;
    if (!smi && !counters) {
      if (engines === "pending") return PENDING;
      if (engineError) return failed(engineError);
      return ABSENT;
    }
    return ok({
      name: smi?.name ?? counters?.name ?? null,
      percent: counters?.percent ?? smi?.percent ?? null,
      temperatureC: smi?.temperatureC ?? null,
      memoryUsedBytes: smi?.memoryUsedBytes ?? counters?.memoryUsedBytes ?? null,
      memoryTotalBytes: smi?.memoryTotalBytes ?? null,
      memoryShared: false,
      powerW: smi?.powerW ?? null,
      engines: counters?.engines ?? [],
    });
  }

  return {
    platform: "windows",
    cheapBackground: false,
    async memoryUsedBytes() {
      return null;
    },
    async cpuTemperature(load) {
      try {
        const data = await helper.request("thermal");
        const sensor = parseCpuSensor(data);
        if (sensor !== null) return ok(sensor);
        const value = parseThermal(data);
        if (value === null || !zone.live(value, load, now())) return ABSENT;
        return ok(value);
      } catch (error) {
        return failed(error);
      }
    },
    gpu: ({ detail, memory }) => gpu(detail, memory),
    async network(at) {
      try {
        const reading = native ? await native.network(at) : null;
        if (reading) {
          network.reset();
          return reading;
        }
        const counters = parseNetCounters(await helper.request("net"));
        if (!counters) return failed(new Error("unexpected network reply"));
        const rate = network.next({ at, ...counters });
        return rate ? ok(rate) : PENDING;
      } catch (error) {
        network.reset();
        native?.reset();
        return failed(error);
      }
    },
    async battery() {
      try {
        const reading = native ? await native.battery() : null;
        if (reading) return reading;
        const battery = parseBattery(await helper.request("battery"));
        return battery ? ok(battery) : ABSENT;
      } catch (error) {
        return failed(error);
      }
    },
    async disk() {
      try {
        const mount = systemDrive();
        const reading = parseStatfs(mount, await statfs(`${mount}\\`));
        return reading ? ok(reading) : failed(new Error("statfs: unexpected output"));
      } catch (error) {
        return failed(error);
      }
    },
    async programs(at) {
      try {
        const result = parseProcesses(await helper.request("procs"), processes, at, cores());
        processes = result.times;
        return result.rows ? ok(rankPrograms(result.rows)) : PENDING;
      } catch (error) {
        processes = null;
        return failed(error);
      }
    },
    async programIcons(names) {
      const wanted = names.filter((name) => typeof name === "string" && name.length > 0).slice(0, 40);
      if (wanted.length === 0) return {};
      const data = await helper.request("icons", encodeUtf8Base64(JSON.stringify(wanted)));
      const icons = data && typeof data === "object" ? (data as { icons?: unknown }).icons : null;
      const result: Record<string, string | null> = {};
      if (icons && typeof icons === "object") {
        for (const name of wanted) {
          const value = (icons as Record<string, unknown>)[name];
          result[name] = typeof value === "string" && value.startsWith("data:image/png;base64,") ? value : null;
        }
      }
      return result;
    },
    async openTaskManager() {
      await helper.request("taskmgr");
    },
    resetNetwork() {
      network.reset();
      native?.reset();
    },
    resetPrograms() {
      processes = null;
    },
    idle() {
      network.reset();
      native?.reset();
      processes = null;
      helper.stop();
    },
    dispose() {
      helper.dispose();
    },
  };
}
