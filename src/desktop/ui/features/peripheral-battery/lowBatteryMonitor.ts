import {
  DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD,
  PERIPHERAL_LOW_BATTERY_HYSTERESIS,
  normalizePeripheralLowBatteryThreshold,
} from "../../lib/settings/peripheralBatterySettings.ts";

export type PeripheralBatterySample = {
  id: string;
  name: string;
  battery: number;
  charging?: boolean;
};

export type PeripheralLowBatteryAlert = {
  id: string;
  name: string;
  battery: number;
};

export type LowBatteryMonitorPolicy = {
  enabled: boolean;
  threshold: number;
};

export function rearmBatteryThreshold(threshold: number): number {
  return Math.min(100, normalizePeripheralLowBatteryThreshold(threshold) + PERIPHERAL_LOW_BATTERY_HYSTERESIS);
}

export class PeripheralLowBatteryMonitor {
  private readonly warned = new Set<string>();
  private latestSamples: readonly PeripheralBatterySample[] | null = null;
  private enabled: boolean;
  private shown = true;
  private threshold: number;
  private minRevision: number;

  constructor(policy: Partial<LowBatteryMonitorPolicy> = {}, initialRevision = -1) {
    this.enabled = policy.enabled ?? true;
    this.threshold = normalizePeripheralLowBatteryThreshold(policy.threshold ?? DEFAULT_PERIPHERAL_LOW_BATTERY_THRESHOLD);
    this.minRevision = initialRevision;
  }

  get warnedIds(): ReadonlySet<string> {
    return this.warned;
  }

  reset(minRevision = -1): void {
    this.warned.clear();
    this.latestSamples = null;
    this.minRevision = minRevision;
  }

  setPolicy(policy: LowBatteryMonitorPolicy, currentRevision?: number): PeripheralLowBatteryAlert[] {
    const nextEnabled = policy.enabled;
    const nextThreshold = normalizePeripheralLowBatteryThreshold(policy.threshold);
    if (!nextEnabled) {
      this.enabled = false;
      this.threshold = nextThreshold;
      this.reset(currentRevision ?? -1);
      return [];
    }
    const wasEnabled = this.enabled;
    const thresholdChanged = nextThreshold !== this.threshold;
    this.enabled = true;
    this.threshold = nextThreshold;
    if (!wasEnabled) {
      this.reset(currentRevision ?? -1);
      return [];
    }
    if (thresholdChanged && this.latestSamples !== null) {
      return this.evaluate(this.latestSamples);
    }
    return [];
  }

  setShown(shown: boolean, unseen: readonly string[] = []): PeripheralLowBatteryAlert[] {
    if (shown === this.shown) return [];
    for (const id of unseen) this.warned.delete(id);
    this.shown = shown;
    return shown && this.enabled && this.latestSamples !== null ? this.evaluate(this.latestSamples) : [];
  }

  ingest(samples: readonly PeripheralBatterySample[], revision?: number): PeripheralLowBatteryAlert[] {
    if (!this.enabled) {
      return [];
    }
    if (revision !== undefined) {
      if (revision <= this.minRevision) {
        return [];
      }
      this.minRevision = revision;
    }
    this.latestSamples = samples.map((sample) => ({ ...sample }));
    return this.evaluate(this.latestSamples);
  }

  private evaluate(samples: readonly PeripheralBatterySample[]): PeripheralLowBatteryAlert[] {
    const alerts: PeripheralLowBatteryAlert[] = [];
    const rearmAt = rearmBatteryThreshold(this.threshold);
    for (const sample of samples) {
      if (!Number.isFinite(sample.battery)) continue;
      const level = Math.max(0, Math.min(100, Math.round(sample.battery)));
      if (sample.charging === true || level >= rearmAt) {
        this.warned.delete(sample.id);
        continue;
      }
      if (this.shown && level <= this.threshold && !this.warned.has(sample.id)) {
        this.warned.add(sample.id);
        alerts.push({ id: sample.id, name: sample.name, battery: level });
      }
    }
    return alerts;
  }
}
