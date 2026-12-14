import { readJson, writeJson } from "./storage.ts";

export type ResumeSample = { at: number; ms: number | null; link: string | null; hiddenMs: number; reused: boolean };

const KEY = "fuyu.resume.v1";
const LIMIT = 20;

export class ResumeLog {
  private samples: ResumeSample[] = [];
  private demoSamples: ResumeSample[] = [];
  private demoMode = false;
  private pending: { started: number; hiddenMs: number; reused: boolean } | null = null;
  private listeners = new Set<() => void>();
  private loaded = false;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = () => (this.demoMode ? this.demoSamples : this.samples);

  enterDemo(now = Date.now()) {
    this.demoMode = true;
    this.pending = null;
    this.demoSamples = [
      { at: now - 42 * 60_000, ms: 210, link: "lan", hiddenMs: 14 * 60_000, reused: true },
      { at: now - 16 * 60_000, ms: 340, link: "lan", hiddenMs: 5 * 60_000, reused: true },
      { at: now - 4 * 60_000, ms: 185, link: "lan", hiddenMs: 45_000, reused: true },
    ];
    this.notify();
  }

  exitDemo() {
    if (!this.demoMode) return;
    this.demoMode = false;
    this.demoSamples = [];
    this.notify();
  }

  async load(): Promise<void> {
    if (this.loaded) return;
    this.loaded = true;
    const saved = await readJson<ResumeSample[]>(KEY).catch(() => null);
    if (Array.isArray(saved)) this.replace([...saved, ...this.samples]);
  }

  start(hiddenMs: number, reused: boolean) {
    if (this.demoMode) return;
    this.pending = { started: Date.now(), hiddenMs, reused };
  }

  reuseFailed() {
    if (this.demoMode) return;
    if (this.pending) this.pending = { ...this.pending, reused: false };
  }

  finish(link: string | null, ok: boolean) {
    if (this.demoMode) return;
    const pending = this.pending;
    if (!pending) return;
    this.pending = null;
    this.replace([...this.samples, { at: Date.now(), ms: ok ? Date.now() - pending.started : null, link, hiddenMs: pending.hiddenMs, reused: pending.reused }]);
    void writeJson(KEY, this.samples).catch(() => undefined);
  }

  clear() {
    if (this.demoMode) {
      this.demoSamples = [];
      this.notify();
      return;
    }
    this.pending = null;
    this.replace([]);
    void writeJson(KEY, []).catch(() => undefined);
  }

  private replace(samples: ResumeSample[]) {
    this.samples = samples.slice(-LIMIT);
    if (!this.demoMode) this.notify();
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}

export const resumeLog = new ResumeLog();
