import {
  BACKGROUND_GPU_INTERVAL_MS,
  BACKGROUND_INTERVAL_MS,
  BATTERY_INTERVAL_MS,
  DISK_INTERVAL_MS,
  GPU_INTERVAL_MS,
  IDLE_STOP_MS,
  PAGE_INTERVAL_MS,
  PROGRAMS_INTERVAL_MS,
  featuresFor,
  historyPoint,
  type MonitorConfig,
  type MonitorFeatures,
  type MonitorHistory,
  type MonitorSample,
} from "../protocol.ts";
import { barHasCells, barHasNetwork } from "./barNeeds.ts";
import type { CpuReading } from "./cpu.ts";
import { History } from "./history.ts";
import { freshReadings, type Readings } from "./readings.ts";
import { HeldNetwork } from "./heldNetwork.ts";
import { RATE_SETTLE_MS } from "./nativeStats.ts";
import { sampleFrom, type SystemInfo } from "./sample.ts";
import { PENDING, UNSUPPORTED, type Source } from "./source.ts";

const SLACK_MS = 100;
const NETWORK_SETTLE_MS = RATE_SETTLE_MS + 100;

export interface SchedulerDeps {
  source: Source;
  config: MonitorConfig;
  now(): number;
  every(callback: () => void, ms: number): () => void;
  after?(callback: () => void, ms: number): () => void;
  idleStopMs?: number;
  readCpu(): CpuReading;
  readMemory(): { totalBytes: number; freeBytes: number };
  info(): SystemInfo;
  publish(sample: MonitorSample): void;
}

type Plan = { page: boolean; bar: boolean; background: boolean };

type Cadence = "gpu" | "programs" | "battery" | "disk" | "bar" | "background";

export class Scheduler {
  readonly features: MonitorFeatures;
  readonly history = new History();
  sample: MonitorSample | null = null;
  private config: MonitorConfig;
  private readonly deps: SchedulerDeps;
  private readonly viewers = new Set<string>();
  private readonly barViewers = new Set<string>();
  private connected = false;
  private readings: Readings;
  private stopTimer: (() => void) | null = null;
  private cancelIdleStop: (() => void) | null = null;
  private hasActivity = false;
  private period = 0;
  private interest: readonly string[] = [];
  private readonly heldNetwork = new HeldNetwork();
  private cancelSettle: (() => void) | null = null;
  private memoryUsed: number | null = null;
  private running: Promise<MonitorSample | null> | null = null;
  private last: Record<Cadence, number> = { gpu: 0, programs: 0, battery: 0, disk: 0, bar: 0, background: 0 };

  constructor(deps: SchedulerDeps) {
    this.deps = deps;
    this.config = deps.config;
    this.features = featuresFor(deps.source.platform);
    this.readings = freshReadings(this.features);
  }

  get pageOpen(): boolean {
    return this.viewers.size > 0;
  }

  get barWatching(): boolean {
    return this.barViewers.size > 0;
  }

  get sampling(): boolean {
    return this.stopTimer !== null;
  }

  get intervalMs(): number {
    return this.period;
  }

  barActive(config = this.config): boolean {
    return barHasCells(config, this.features);
  }

  barDisplayed(config = this.config): boolean {
    return this.barViewers.size > 0 && this.barActive(config);
  }

  private barNetwork(): boolean {
    return barHasNetwork(this.config, this.features);
  }

  setInterest(interest: readonly string[]): void {
    const lost = (name: string) => this.interest.includes(name) && !interest.includes(name);
    if (lost("bar")) for (const id of [...this.barViewers]) this.watchBar(id, false);
    if (lost("page")) for (const id of [...this.viewers]) this.watch(id, false);
    this.interest = [...interest];
    this.setConnected(interest.includes("connected"));
  }

  setConnected(connected: boolean): void {
    const keptNetwork = this.keepsNetwork();
    this.connected = connected;
    if (!connected) {
      const wasPageOpen = this.pageOpen;
      this.viewers.clear();
      this.barViewers.clear();
      if (wasPageOpen) this.pageClosed();
      if (this.heldNetwork.waiting) this.forgetNetwork();
    }
    if (keptNetwork && !this.keepsNetwork() && !this.pageOpen) this.forgetNetwork();
    this.sync();
  }

  setConfig(config: MonitorConfig): void {
    const prev = this.config;
    const keptNetwork = this.keepsNetwork();
    this.config = config;
    if (!prev.barDisk && config.barDisk) this.last.disk = 0;
    if (!prev.barBattery && config.barBattery) this.last.battery = 0;
    if (keptNetwork && !this.keepsNetwork() && !this.pageOpen) this.forgetNetwork();
    this.sync();
  }

  watch(viewerId: string, active: boolean): void {
    const wasOpen = this.pageOpen;
    if (active) this.viewers.add(viewerId);
    else this.viewers.delete(viewerId);
    if (wasOpen && !this.pageOpen) this.pageClosed();
    if (!wasOpen && this.pageOpen) {
      this.last = { ...this.last, gpu: 0, programs: 0, battery: 0 };
      if (this.heldNetwork.waiting) this.forgetNetwork();
    }
    this.sync();
  }

  watchBar(viewerId: string, active: boolean): void {
    const keptNetwork = this.keepsNetwork();
    if (active) this.barViewers.add(viewerId);
    else this.barViewers.delete(viewerId);
    if (keptNetwork && !this.keepsNetwork() && !this.pageOpen) this.forgetNetwork(this.heldNetwork.shown(this.readings.network));
    this.sync();
  }

  historySnapshot(): MonitorHistory {
    return this.history.snapshot(this.deps.now());
  }

  readInstant(): MonitorSample {
    const now = this.deps.now();
    const cpu = this.deps.readCpu();
    const sample = this.buildSample(now, cpu, null);
    this.sample = sample;
    return sample;
  }

  stop(): void {
    this.cancelSettle?.();
    this.clearIdleStop();
    this.stopSampling();
  }

  scheduleIdleStop(): void {
    if (this.cancelIdleStop || this.wantedPeriod() > 0) return;
    const finish = () => {
      this.cancelIdleStop = null;
      if (this.wantedPeriod() > 0) return;
      this.hasActivity = false;
      this.source.idle();
      this.forgetNetwork();
      this.source.resetPrograms();
    };
    if (this.deps.after) {
      this.cancelIdleStop = this.deps.after(finish, this.idleStopMs());
    } else {
      finish();
    }
  }

  sync(): void {
    const period = this.wantedPeriod();
    if (period === 0) {
      this.stopSampling();
      if (this.hasActivity) this.scheduleIdleStop();
      return;
    }
    this.clearIdleStop();
    this.hasActivity = true;
    if (period === this.period && this.stopTimer !== null) return;
    this.stopSampling();
    this.period = period;
    this.stopTimer = this.deps.every(() => {
      void this.tick();
    }, period);
  }

  tick(force = false): Promise<MonitorSample | null> {
    if (this.running) return this.running;
    const task = this.run(force).finally(() => {
      this.running = null;
    });
    this.running = task;
    return task;
  }

  private idleStopMs(): number {
    return this.deps.idleStopMs ?? IDLE_STOP_MS;
  }

  private stopSampling(): void {
    this.stopTimer?.();
    this.stopTimer = null;
    this.period = 0;
  }

  private clearIdleStop(): void {
    if (this.cancelIdleStop) {
      this.cancelIdleStop();
      this.cancelIdleStop = null;
    }
  }

  private wantedPeriod(): number {
    if (this.pageOpen) return PAGE_INTERVAL_MS;
    if (this.barDisplayed()) return Math.min(this.config.intervalMs, BACKGROUND_INTERVAL_MS);
    return this.recording() ? BACKGROUND_INTERVAL_MS : 0;
  }

  private recording(): boolean {
    return this.connected || this.config.backgroundHistory;
  }

  private backgroundExtras(): boolean {
    return this.config.backgroundHistory || (this.connected && this.source.cheapBackground);
  }

  private backgroundGpuEvery(): number {
    return this.config.backgroundHistory ? BACKGROUND_INTERVAL_MS : BACKGROUND_GPU_INTERVAL_MS;
  }

  private async readMemoryUsed(plan: Plan, force: boolean): Promise<number | null> {
    const shown = plan.page || (plan.bar && this.config.barMemory);
    if (!shown && !force && this.memoryUsed !== null) return this.memoryUsed;
    this.memoryUsed = await this.source.memoryUsedBytes().catch(() => null);
    return this.memoryUsed;
  }

  private keepsNetwork(): boolean {
    return this.backgroundExtras() || (this.barDisplayed() && this.barNetwork());
  }

  private due(key: Cadence, now: number, every: number): boolean {
    return now - this.last[key] >= every - SLACK_MS;
  }

  private dueOrPending(key: "battery" | "disk", now: number, every: number): boolean {
    return this.readings[key].status === "pending" || this.due(key, now, every);
  }

  private plan(now: number, force: boolean): Plan {
    const page = this.pageOpen;
    const barOn = this.barDisplayed();
    const bar = barOn && (force || this.due("bar", now, this.config.intervalMs));
    const background = !page && (barOn || this.recording()) && (force || this.due("background", now, BACKGROUND_INTERVAL_MS));
    return { page, bar, background };
  }

  private async run(force: boolean): Promise<MonitorSample | null> {
    const now = this.deps.now();
    const plan = this.plan(now, force);
    if (!plan.page && !plan.bar && !plan.background) return this.sample;
    if (plan.bar) this.last.bar = now;
    if (plan.background) this.last.background = now;
    const cpu = this.deps.readCpu();
    if (force && (!this.sample || now - this.sample.takenAt >= this.idleStopMs())) {
      const quick = this.buildSample(now, cpu, null);
      this.sample = quick;
      this.deps.publish(quick);
    }
    const { source } = this;
    const jobs: Promise<void>[] = [];
    const read = <K extends keyof Readings>(key: K, task: () => Promise<Readings[K]>) => {
      jobs.push(
        task().then(
          (value) => {
            this.readings[key] = value;
          },
          (error: unknown) => {
            this.readings[key] = { status: "error", message: error instanceof Error ? error.message : String(error) };
          },
        ),
      );
    };
    const memory = this.readMemoryUsed(plan, force);
    const features = this.features;
    const config = this.config;
    if (plan.page) {
      if (features.network) read("network", () => source.network(now));
      if (features.cpuTemperature) read("cpuTemperatureC", () => source.cpuTemperature(cpu.percent));
      if (features.gpu && this.due("gpu", now, GPU_INTERVAL_MS)) {
        this.last.gpu = now;
        read("gpu", () => source.gpu({ detail: true, memory: true }));
      }
      if (features.programs && this.due("programs", now, PROGRAMS_INTERVAL_MS)) {
        this.last.programs = now;
        read("programs", () => source.programs(now));
      }
    } else {
      const barCpuTemperature = plan.bar && config.barCpuTemperature && features.cpuTemperature;
      const barGpuTemperature = plan.bar && config.barGpuTemperature && features.gpuTemperature;
      const barVram = plan.bar && config.barVram && features.gpu;
      const barNetwork = plan.bar && this.barNetwork();
      const extras = plan.background && this.backgroundExtras();
      if (features.network && (extras || barNetwork)) read("network", () => source.network(now));
      if (barCpuTemperature) read("cpuTemperatureC", () => source.cpuTemperature(cpu.percent));
      const gpuEvery = barGpuTemperature || barVram ? GPU_INTERVAL_MS : this.backgroundGpuEvery();
      if (features.gpu && (extras || barGpuTemperature || barVram) && this.due("gpu", now, gpuEvery)) {
        this.last.gpu = now;
        read("gpu", () => source.gpu({ detail: false, memory: barVram }));
      }
    }
    if (features.disk && (plan.page ? this.barDisplayed() : plan.bar) && config.barDisk && this.dueOrPending("disk", now, DISK_INTERVAL_MS)) {
      this.last.disk = now;
      read("disk", () => source.disk());
    }
    if (features.battery && (plan.page || (plan.bar && config.barBattery)) && this.dueOrPending("battery", now, BATTERY_INTERVAL_MS)) {
      this.last.battery = now;
      read("battery", () => source.battery());
    }
    const usedFromSource = await memory;
    await Promise.all(jobs);
    const sample = this.buildSample(now, cpu, usedFromSource);
    this.sample = sample;
    if (plan.page || plan.background) this.history.add(historyPoint({ ...sample, network: this.readings.network }));
    if (plan.bar && this.heldNetwork.waiting) this.settleNetwork();
    this.deps.publish(sample);
    return sample;
  }

  private get source(): Source {
    return this.deps.source;
  }

  private buildSample(now: number, cpu: CpuReading, usedFromSource: number | null): MonitorSample {
    return sampleFrom({
      takenAt: now,
      platform: this.source.platform,
      cpu,
      memory: this.deps.readMemory(),
      usedFromSource,
      info: this.deps.info(),
      readings: { ...this.readings, network: this.heldNetwork.shown(this.readings.network) },
    });
  }

  private settleNetwork(): void {
    this.cancelSettle?.();
    this.cancelSettle = this.deps.after?.(() => void this.readNetworkAgain(), NETWORK_SETTLE_MS) ?? null;
  }

  private async readNetworkAgain(): Promise<void> {
    this.cancelSettle = null;
    if (!this.heldNetwork.waiting || !this.keepsNetwork()) return;
    const reading = await this.source.network(this.deps.now()).catch(() => PENDING);
    if (reading.status === "pending" || !this.keepsNetwork()) return;
    this.readings.network = reading;
    if (!this.sample) return;
    this.sample = { ...this.sample, network: this.heldNetwork.shown(reading) };
    this.deps.publish(this.sample);
  }

  private pageClosed(): void {
    const { battery, disk, network } = this.readings;
    this.source.resetPrograms();
    this.readings = freshReadings(this.features);
    this.last.gpu = 0;
    if (this.barDisplayed() && this.config.barBattery) this.readings.battery = battery;
    if (this.barDisplayed() && this.config.barDisk) this.readings.disk = disk;
    if (!this.keepsNetwork()) this.forgetNetwork(this.barNetwork() ? network : null);
  }

  private forgetNetwork(hold: Readings["network"] | null = null): void {
    this.source.resetNetwork();
    this.readings.network = this.features.network ? PENDING : UNSUPPORTED;
    this.heldNetwork.drop();
    if (hold) this.heldNetwork.hold(hold);
    if (this.sample) this.sample = { ...this.sample, network: this.heldNetwork.shown(this.readings.network) };
  }
}
