import { readMacVolumeNames } from "./watcher.ts";

export const WATCH_IDLE_STOP_MS = 15_000;
export const POLL_FALLBACK_MS = 5000;

export interface DriveMonitorDeps {
  platform: string;
  schedule(fn: () => void, ms: number): () => void;
  every(fn: () => void, ms: number): () => Promise<void> | void;
  startWatch(onChange: () => void, onLost: () => void): () => void;
  scan(polled?: boolean): void;
  readVolumeNames?: () => string[];
  idleStopMs?: number;
  pollMs?: number;
}

export class DriveMonitor {
  private readonly deps: DriveMonitorDeps;
  private active = false;
  private disposed = false;
  private stopWatcher: (() => void) | null = null;
  private stopPoll: (() => Promise<void> | void) | null = null;
  private cancelIdleStop: (() => void) | null = null;
  private lastVolumesKey = "";

  constructor(deps: DriveMonitorDeps) {
    this.deps = deps;
  }

  get watching(): boolean {
    return this.active;
  }

  sync(needed: boolean): void {
    if (this.disposed) return;
    if (needed) {
      this.clearIdleStop();
      if (!this.active) this.start();
      return;
    }
    if (!this.active || this.cancelIdleStop) return;
    this.cancelIdleStop = this.deps.schedule(() => {
      this.cancelIdleStop = null;
      this.stopNow();
    }, this.deps.idleStopMs ?? WATCH_IDLE_STOP_MS);
  }

  dispose(): void {
    this.disposed = true;
    this.clearIdleStop();
    this.stopNow();
  }

  private start(): void {
    this.active = true;
    this.stopWatcher = this.deps.startWatch(
      () => {
        if (!this.disposed) this.deps.scan();
      },
      () => {
        if (!this.disposed && this.active) this.startFallbackPoll();
      },
    );
    if (this.deps.platform === "darwin") {
      this.lastVolumesKey = this.volumesKey();
      this.stopPoll = this.deps.every(() => {
        if (this.disposed || !this.active) return;
        const next = this.volumesKey();
        if (next !== this.lastVolumesKey) {
          this.lastVolumesKey = next;
          this.deps.scan();
        }
      }, this.deps.pollMs ?? POLL_FALLBACK_MS);
    }
    this.deps.scan();
  }

  private startFallbackPoll(): void {
    if (this.stopPoll || !this.active || this.disposed) return;
    this.stopPoll = this.deps.every(() => {
      if (!this.disposed && this.active) this.deps.scan(true);
    }, this.deps.pollMs ?? POLL_FALLBACK_MS);
  }

  private volumesKey(): string {
    const read = this.deps.readVolumeNames ?? readMacVolumeNames;
    return JSON.stringify([...read()].sort());
  }

  private clearIdleStop(): void {
    if (this.cancelIdleStop) {
      this.cancelIdleStop();
      this.cancelIdleStop = null;
    }
  }

  private stopNow(): void {
    if (!this.active && !this.stopWatcher && !this.stopPoll) return;
    this.active = false;
    const watcher = this.stopWatcher;
    this.stopWatcher = null;
    watcher?.();
    const poll = this.stopPoll;
    this.stopPoll = null;
    if (poll) void poll();
  }
}
