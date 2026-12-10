import { readJson, writeJson } from "./storage.ts";

export type ResumeSample = { at: number; ms: number | null; link: string | null; hiddenMs: number; reused: boolean };

const KEY = "fuyu.resume.v1";
const LIMIT = 20;

class ResumeLog {
  private samples: ResumeSample[] = [];
  private pending: { started: number; hiddenMs: number; reused: boolean } | null = null;
  private listeners = new Set<() => void>();
  private loaded = false;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  snapshot = () => this.samples;

  async load(): Promise<void> {
    if (this.loaded) return;
    this.loaded = true;
    const saved = await readJson<ResumeSample[]>(KEY).catch(() => null);
    if (Array.isArray(saved)) this.replace([...saved, ...this.samples]);
  }

  start(hiddenMs: number, reused: boolean) {
    this.pending = { started: Date.now(), hiddenMs, reused };
  }

  reuseFailed() {
    if (this.pending) this.pending = { ...this.pending, reused: false };
  }

  finish(link: string | null, ok: boolean) {
    const pending = this.pending;
    if (!pending) return;
    this.pending = null;
    this.replace([...this.samples, { at: Date.now(), ms: ok ? Date.now() - pending.started : null, link, hiddenMs: pending.hiddenMs, reused: pending.reused }]);
    void writeJson(KEY, this.samples).catch(() => undefined);
  }

  clear() {
    this.pending = null;
    this.replace([]);
    void writeJson(KEY, []).catch(() => undefined);
  }

  private replace(samples: ResumeSample[]) {
    this.samples = samples.slice(-LIMIT);
    for (const listener of this.listeners) listener();
  }
}

export const resumeLog = new ResumeLog();
