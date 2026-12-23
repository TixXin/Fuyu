import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { arch, cpus, freemem, hostname, platform, totalmem, uptime } from "node:os";
import { join } from "node:path";
import type { Context } from "@fuyu/plugin-base";
import { systemControlV1 } from "@fuyu/plugin-services";
import {
  DEFAULT_CONFIG,
  METHODS,
  TOPICS,
  type Locale,
  type MonitorConfig,
  type MonitorState,
  type Platform,
  type ProgramIcons,
} from "./protocol.ts";
import { watchMonitorPresence } from "./presence.ts";
import { mergeConfig, normalizeLocale, parseConfigFile } from "./host/config.ts";
import { CpuMeter } from "./host/cpu.ts";
import { nodeExec, type Exec } from "./host/exec.ts";
import { createMacSource } from "./host/mac/source.ts";
import { Scheduler } from "./host/scheduler.ts";
import { unsupportedSource, type Source } from "./host/source.ts";
import { PowerShellHelper } from "./host/win/helper.ts";
import type { ReadStats } from "./host/nativeStats.ts";
import { createWindowsSource } from "./host/win/source.ts";
import type { FixedZoneStore } from "./host/win/thermalZone.ts";

export const name = "@fuyu/system-monitor";
export const inject = { clients: null, "system-control/v1": { required: false } };

const CONFIG_FILE = "config.json";
const ZONE_FILE = "thermal-zone.json";

function loadConfig(dir: string): MonitorConfig {
  const file = join(dir, CONFIG_FILE);
  if (!existsSync(file)) return { ...DEFAULT_CONFIG };
  try {
    return parseConfigFile(readFileSync(file, "utf8"));
  } catch {
    return { ...DEFAULT_CONFIG };
  }
}

function saveConfig(dir: string, config: MonitorConfig): void {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, CONFIG_FILE), `${JSON.stringify(config, null, 2)}\n`, "utf8");
}

function zoneStore(dir: string): FixedZoneStore {
  const file = join(dir, ZONE_FILE);
  return {
    load() {
      try {
        const value: unknown = (JSON.parse(readFileSync(file, "utf8")) as { fixedC?: unknown }).fixedC;
        return typeof value === "number" && Number.isFinite(value) ? value : null;
      } catch {
        return null;
      }
    },
    save(value) {
      try {
        mkdirSync(dir, { recursive: true });
        writeFileSync(file, `${JSON.stringify({ fixedC: value })}\n`, "utf8");
      } catch {
        return;
      }
    },
  };
}

function currentPlatform(): Platform {
  const value = platform();
  if (value === "win32") return "windows";
  if (value === "darwin") return "macos";
  return "other";
}

function statsReader(ctx: Context): ReadStats | null {
  try {
    const client = ctx.services.get(systemControlV1);
    return () => client.stats();
  } catch {
    return null;
  }
}

export function createSource(ctx: Context, exec: Exec, kind: Platform): Source {
  const cores = () => Math.max(1, cpus().length);
  if (kind === "macos") return createMacSource(exec, cores, totalmem, { readStats: statsReader(ctx) });
  if (kind === "windows") {
    const helper = new PowerShellHelper({
      exec,
      now: Date.now,
      after: (callback, ms) => ctx.setTimeout(callback, ms),
    });
    return createWindowsSource({
      exec,
      helper,
      now: Date.now,
      cores,
      readStats: statsReader(ctx),
      zoneStore: zoneStore(ctx.dataDir),
    });
  }
  return unsupportedSource(kind);
}

export function apply(ctx: Context) {
  let config = loadConfig(ctx.dataDir);
  const meter = new CpuMeter();
  const source = createSource(ctx, nodeExec, currentPlatform());
  let disposed = false;

  const scheduler = new Scheduler({
    source,
    config,
    now: Date.now,
    every: (callback, ms) => ctx.setInterval(callback, ms),
    after: (callback, ms) => ctx.setTimeout(callback, ms),
    readCpu: () => meter.read(cpus()),
    readMemory: () => ({ totalBytes: totalmem(), freeBytes: freemem() }),
    info: () => ({ uptimeSec: Math.max(0, Math.floor(uptime())), hostname: hostname(), arch: arch() }),
    publish: () => {
      if (!disposed) publish();
    },
  });

  ctx.effect(() => () => {
    disposed = true;
    scheduler.stop();
    source.dispose();
  }, "system-monitor source");

  const snapshot = (): MonitorState => ({
    config,
    platform: source.platform,
    features: scheduler.features,
    sample: scheduler.sample,
    sampling: scheduler.sampling,
    updatedAt: Date.now(),
  });

  function publish() {
    ctx.clients.publish(TOPICS.state, snapshot());
  }

  function updateConfig(next: MonitorConfig) {
    const changed = JSON.stringify(next) !== JSON.stringify(config);
    config = next;
    if (changed) saveConfig(ctx.dataDir, config);
    scheduler.setConfig(config);
  }

  function takeLocale(locale: unknown) {
    if (locale && normalizeLocale(locale) !== config.locale) {
      updateConfig({ ...config, locale: normalizeLocale(locale) });
    }
  }

  watchMonitorPresence(ctx, (connected) => {
    if (disposed) return;
    scheduler.setConnected(connected);
    publish();
  });

  scheduler.sync();

  ctx.clients.handle(METHODS.getState, async (params?: { locale?: Locale }) => {
    takeLocale(params?.locale);
    if (!scheduler.sample) scheduler.readInstant();
    return snapshot();
  });

  ctx.clients.handle(
    METHODS.watchPage,
    async (params?: { viewerId?: string; active?: boolean; locale?: Locale }) => {
      const id = typeof params?.viewerId === "string" ? params.viewerId.trim() : "";
      takeLocale(params?.locale);
      if (id) scheduler.watch(id, params?.active === true);
      if (params?.active) await scheduler.tick(true);
      publish();
      return snapshot();
    },
  );

  ctx.clients.handle(
    METHODS.watchBar,
    async (params?: { viewerId?: string; active?: boolean; locale?: Locale }) => {
      const id = typeof params?.viewerId === "string" ? params.viewerId.trim() : "";
      takeLocale(params?.locale);
      if (id) scheduler.watchBar(id, params?.active === true);
      if (params?.active) {
        if (scheduler.barDisplayed()) await scheduler.tick(true);
        else if (!scheduler.sample) scheduler.readInstant();
      }
      publish();
      return snapshot();
    },
  );

  ctx.clients.handle(METHODS.setConfig, async (params?: Partial<MonitorConfig>) => {
    updateConfig(mergeConfig(config, params));
    if (scheduler.sampling) await scheduler.tick(true);
    else if (!scheduler.sample) scheduler.readInstant();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.refresh, async (params?: { locale?: Locale }) => {
    takeLocale(params?.locale);
    if (scheduler.sampling) await scheduler.tick(true);
    else scheduler.readInstant();
    publish();
    return snapshot();
  });

  ctx.clients.handle(METHODS.getHistory, async () => scheduler.historySnapshot());

  ctx.clients.handle(METHODS.getProgramIcons, async (params?: { names?: unknown }): Promise<ProgramIcons> => {
    const names = Array.isArray(params?.names) ? params.names.filter((item): item is string => typeof item === "string") : [];
    try {
      return { icons: await source.programIcons(names) };
    } finally {
      if (!scheduler.sampling) scheduler.scheduleIdleStop();
    }
  });

  ctx.clients.handle(METHODS.openTaskManager, async () => {
    try {
      await source.openTaskManager();
      return { ok: true };
    } finally {
      if (!scheduler.sampling) scheduler.scheduleIdleStop();
    }
  });
}
