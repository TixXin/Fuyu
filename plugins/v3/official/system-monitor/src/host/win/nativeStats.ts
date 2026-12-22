import type { BatteryReading, NetworkReading, Reading } from "../../protocol.ts";
import { ABSENT, PENDING, ok } from "../source.ts";

export const RATE_SETTLE_MS = 500;

export interface SystemStats {
  network: { down: number; up: number } | null;
  battery: { level: number | null; pluggedIn: boolean; charging: boolean } | null;
}

export type ReadStats = () => Promise<SystemStats>;

const NO_SERVICE = new Set(["not-ready", "no-method"]);

export class NativeStats {
  private readonly read: ReadStats;
  private baselineAt: number | null = null;

  constructor(read: ReadStats) {
    this.read = read;
  }

  reset(): void {
    this.baselineAt = null;
  }

  async network(at: number): Promise<Reading<NetworkReading> | null> {
    const stats = await this.stats();
    if (!stats) {
      this.reset();
      return null;
    }
    if (this.baselineAt === null) this.baselineAt = at;
    if (!stats.network || at - this.baselineAt < RATE_SETTLE_MS) return PENDING;
    return ok({
      downBytesPerSec: Math.max(0, Math.round(stats.network.down)),
      upBytesPerSec: Math.max(0, Math.round(stats.network.up)),
    });
  }

  async battery(): Promise<Reading<BatteryReading> | null> {
    const stats = await this.stats();
    if (!stats) return null;
    const { battery } = stats;
    if (!battery || battery.level === null) return ABSENT;
    return ok({
      percent: Math.max(0, Math.min(100, Math.round(battery.level))),
      charging: battery.charging,
      pluggedIn: battery.pluggedIn,
    });
  }

  private async stats(): Promise<SystemStats | null> {
    try {
      return await this.read();
    } catch (error) {
      if (NO_SERVICE.has(String((error as { code?: unknown } | null)?.code))) return null;
      throw error;
    }
  }
}
