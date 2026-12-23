import { statfs as nodeStatfs } from "node:fs";
import type { DiskReading } from "../../protocol.ts";
import type { Exec } from "../exec.ts";
import { NativeStats, type ReadStats } from "../nativeStats.ts";
import { rankPrograms } from "../programs.ts";
import { NetworkMeter } from "../rates.ts";
import { ABSENT, PENDING, UNSUPPORTED, failed, ok, type Source } from "../source.ts";
import { parseDf, parseIoreg, parseMacDisk, parseNetstat, parsePmset, parsePs, parseVmStat } from "./parse.ts";

export const MAC_COMMANDS = {
  vmStat: ["/usr/bin/vm_stat", []],
  netstat: ["/usr/sbin/netstat", ["-ibn"]],
  ps: ["/bin/ps", ["-Axo", "pid=,pcpu=,rss=,comm="]],
  pmset: ["/usr/bin/pmset", ["-g", "batt"]],
  diskSpace: [
    "/usr/bin/osascript",
    [
      "-l",
      "JavaScript",
      "-e",
      'ObjC.import("Foundation")',
      "-e",
      'const u = $.NSURL.fileURLWithPath("/")',
      "-e",
      'const a = "NSURLVolumeTotalCapacityKey", b = "NSURLVolumeAvailableCapacityForImportantUsageKey", c = "NSURLVolumeAvailableCapacityKey"',
      "-e",
      "const r = u.resourceValuesForKeysError([a, b, c], null)",
      "-e",
      "const n = (k) => { const v = r ? r.objectForKey(k) : null; return v ? Number(v.js) : null; }",
      "-e",
      "JSON.stringify({ total: n(a), free: n(b) ?? n(c) })",
    ],
  ],
  df: ["/bin/df", ["-k", "/"]],
  ioreg: ["/usr/sbin/ioreg", ["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"]],
  activityMonitor: ["/usr/bin/open", ["-b", "com.apple.ActivityMonitor"]],
} as const satisfies Record<string, readonly [string, readonly string[]]>;

type CommandName = keyof typeof MAC_COMMANDS;

export const PURGEABLE_REFRESH_MS = 5 * 60_000;
export const PURGEABLE_DRIFT_BYTES = 1e9;

export interface MacSourceOptions {
  now?: () => number;
  readStats?: ReadStats | null;
  freeSpace?: () => Promise<number | null>;
}

interface MeasuredDisk {
  at: number;
  reading: DiskReading;
  plainFree: number;
}

function defaultFreeSpace(): Promise<number | null> {
  return new Promise((resolve) => {
    nodeStatfs("/", (error, stats) => {
      const free = error ? Number.NaN : Number(stats.bavail) * Number(stats.bsize);
      resolve(Number.isFinite(free) && free >= 0 ? free : null);
    });
  });
}

export function createMacSource(
  exec: Exec,
  cores: () => number,
  systemMemory: () => number,
  { now = Date.now, readStats = null, freeSpace = defaultFreeSpace }: MacSourceOptions = {},
): Source {
  const network = new NetworkMeter();
  const native = readStats ? new NativeStats(readStats) : null;
  let measured: MeasuredDisk | null = null;
  const run = (name: CommandName) => {
    const [file, args] = MAC_COMMANDS[name];
    return exec.run(file, args);
  };

  return {
    platform: "macos",
    cheapBackground: true,
    async memoryUsedBytes() {
      try {
        return parseVmStat(await run("vmStat"))?.usedBytes ?? null;
      } catch {
        return null;
      }
    },
    async cpuTemperature() {
      return UNSUPPORTED;
    },
    async gpu() {
      try {
        const gpu = parseIoreg(await run("ioreg"));
        if (!gpu) return ABSENT;
        return ok({
          name: gpu.name,
          percent: gpu.percent,
          temperatureC: null,
          memoryUsedBytes: gpu.memoryUsedBytes,
          memoryTotalBytes: gpu.memoryUsedBytes === null ? null : systemMemory(),
          memoryShared: true,
          powerW: null,
          engines: [],
        });
      } catch (error) {
        return failed(error);
      }
    },
    async network(at) {
      try {
        const reading = native ? await native.network(at) : null;
        if (reading) {
          network.reset();
          return reading;
        }
        const counters = parseNetstat(await run("netstat"));
        if (!counters) return failed(new Error("netstat: unexpected output"));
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
        const { battery } = parsePmset(await run("pmset"));
        return battery ? ok(battery) : ABSENT;
      } catch (error) {
        return failed(error);
      }
    },
    async disk() {
      const plainFree = await freeSpace();
      if (measured && plainFree !== null) {
        const drift = plainFree - measured.plainFree;
        if (now() - measured.at < PURGEABLE_REFRESH_MS && Math.abs(drift) < PURGEABLE_DRIFT_BYTES) {
          const { mount, totalBytes, freeBytes } = measured.reading;
          return ok({ mount, totalBytes, freeBytes: Math.max(0, Math.min(totalBytes, freeBytes + drift)) });
        }
      }
      const fromFoundation = await run("diskSpace").then(parseMacDisk, () => null);
      measured = fromFoundation && plainFree !== null ? { at: now(), reading: fromFoundation, plainFree } : null;
      if (fromFoundation) return ok(fromFoundation);
      try {
        const reading = parseDf(await run("df"));
        return reading ? ok(reading) : failed(new Error("df: unexpected output"));
      } catch (error) {
        return failed(error);
      }
    },
    async programs() {
      try {
        const rows = parsePs(await run("ps"), cores());
        return ok(rankPrograms(rows));
      } catch (error) {
        return failed(error);
      }
    },
    async programIcons() {
      return {};
    },
    async openTaskManager() {
      const [file, args] = MAC_COMMANDS.activityMonitor;
      await exec.launch(file, args);
    },
    resetNetwork() {
      network.reset();
      native?.reset();
    },
    resetPrograms() {},
    idle() {
      network.reset();
      native?.reset();
    },
    dispose() {},
  };
}
