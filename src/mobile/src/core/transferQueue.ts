import { fetchFile, sendFile, type Abort, type Fetched, type ShelfCall, type Sink, type Source } from "./fileTransfer.ts";

export type JobState = "queued" | "running" | "done" | "failed" | "cancelled";
export type Job = { id: number; kind: "send" | "fetch"; name: string; done: number; total: number; state: JobState; error: string | null; result: Fetched | null };

type Task = (abort: Abort, progress: (done: number, total: number) => void) => Promise<Fetched | null>;

const codeOf = (error: unknown) => {
  const code = (error as { code?: unknown })?.code;
  return typeof code === "string" && code ? code : "FAILED";
};

export class TransferQueue {
  private jobs: Job[] = [];
  private readonly tasks = new Map<number, Task>();
  private readonly aborts = new Map<number, Abort>();
  private readonly listeners = new Set<() => void>();
  private next = 1;
  private running = false;
  private readonly call: () => ShelfCall;
  private readonly open: (name: string, bytes: number) => Promise<Sink>;
  private readonly nextId: () => number;

  constructor(call: () => ShelfCall, open: (name: string, bytes: number) => Promise<Sink>, nextId?: () => number) {
    this.call = call;
    this.open = open;
    this.nextId = nextId ?? (() => this.next++);
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  snapshot = () => this.jobs;

  private patch(id: number, change: Partial<Job>) {
    this.jobs = this.jobs.map((job) => (job.id === id ? { ...job, ...change } : job));
    for (const listener of this.listeners) listener();
  }

  private add(kind: Job["kind"], name: string, total: number, task: Task): number {
    const id = this.nextId();
    this.tasks.set(id, task);
    this.aborts.set(id, { aborted: false });
    this.jobs = [...this.jobs, { id, kind, name, done: 0, total, state: "queued", error: null, result: null }];
    for (const listener of this.listeners) listener();
    void this.pump();
    return id;
  }

  send(source: Source): number {
    return this.add("send", source.name, source.bytes, (abort, onProgress) => sendFile(this.call(), source, { abort, onProgress }).then(() => null));
  }

  fetch(id: string, name: string, bytes: number): number {
    return this.add("fetch", name, bytes, (abort, onProgress) => fetchFile(this.call(), id, this.open, { abort, onProgress }));
  }

  cancel(id: number): void {
    const abort = this.aborts.get(id);
    if (abort) abort.aborted = true;
    const job = this.jobs.find((item) => item.id === id);
    if (job?.state === "queued") {
      this.tasks.delete(id);
      this.patch(id, { state: "cancelled" });
    }
  }

  clearFinished(): void {
    this.jobs = this.jobs.filter((job) => job.state === "queued" || job.state === "running");
    for (const listener of this.listeners) listener();
  }

  cancelAll(): void {
    for (const abort of this.aborts.values()) abort.aborted = true;
    this.aborts.clear();
    this.tasks.clear();
    this.jobs = [];
    for (const listener of this.listeners) listener();
  }

  private async pump(): Promise<void> {
    if (this.running) return;
    this.running = true;
    try {
      for (let job = this.jobs.find((item) => item.state === "queued"); job; job = this.jobs.find((item) => item.state === "queued")) {
        const task = this.tasks.get(job.id);
        const abort = this.aborts.get(job.id) ?? { aborted: false };
        this.tasks.delete(job.id);
        if (!task) continue;
        const id = job.id;
        let shown = -1;
        this.patch(id, { state: "running" });
        try {
          const result = await task(abort, (done, total) => {
            const step = total ? Math.floor((done / total) * 100) : 100;
            if (step === shown) return;
            shown = step;
            this.patch(id, { done, total });
          });
          this.patch(id, { state: "done", result, done: this.jobs.find((item) => item.id === id)?.total ?? 0 });
        } catch (error) {
          const code = codeOf(error);
          this.patch(id, code === "CANCELLED" ? { state: "cancelled" } : { state: "failed", error: code });
        } finally {
          this.aborts.delete(id);
        }
      }
    } finally {
      this.running = false;
    }
  }
}
