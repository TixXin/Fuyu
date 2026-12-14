import type { ShelfCall, Sink, Source } from "./fileTransfer.ts";
import { TransferQueue, type Job } from "./transferQueue.ts";

const EMPTY_JOBS: Job[] = [];

export type TransferHubDeps = {
  currentScope: () => string | null;
  subscribeScope: (listener: () => void) => () => void;
  onForget: (listener: (id: string) => void) => () => void;
  callFor: (scopeId: string) => ShelfCall;
  open: (name: string, bytes: number) => Promise<Sink>;
};

export class TransferHub {
  private readonly queues = new Map<string, { queue: TransferQueue; off: () => void }>();
  private readonly listeners = new Set<() => void>();
  private readonly deps: TransferHubDeps;
  private activeScope: string | null;
  private nextJobId = 1;

  constructor(deps: TransferHubDeps) {
    this.deps = deps;
    this.activeScope = deps.currentScope();
    deps.subscribeScope(() => {
      const next = deps.currentScope();
      if (next === this.activeScope) return;
      this.activeScope = next;
      this.notify();
    });
    deps.onForget((id) => this.drop(id));
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };

  snapshot = (): Job[] => {
    if (!this.activeScope) return EMPTY_JOBS;
    return this.queues.get(this.activeScope)?.queue.snapshot() ?? EMPTY_JOBS;
  };

  send(source: Source): number {
    const queue = this.ensureActive();
    return queue ? queue.send(source) : -1;
  }

  fetch(id: string, name: string, bytes: number): number {
    const queue = this.ensureActive();
    return queue ? queue.fetch(id, name, bytes) : -1;
  }

  cancel(id: number): void {
    this.currentQueue()?.cancel(id);
  }

  clearFinished(): void {
    this.currentQueue()?.clearFinished();
  }

  drop(scopeId: string): void {
    const entry = this.queues.get(scopeId);
    if (!entry) return;
    this.queues.delete(scopeId);
    entry.off();
    entry.queue.cancelAll();
    if (this.activeScope === scopeId) this.notify();
  }

  private currentQueue(): TransferQueue | null {
    return this.activeScope ? this.queues.get(this.activeScope)?.queue ?? null : null;
  }

  private ensureActive(): TransferQueue | null {
    const scopeId = this.activeScope;
    if (!scopeId) return null;
    const existing = this.queues.get(scopeId);
    if (existing) return existing.queue;
    const queue = new TransferQueue(() => this.deps.callFor(scopeId), this.deps.open, () => this.nextJobId++);
    const off = queue.subscribe(() => {
      if (this.activeScope === scopeId) this.notify();
    });
    this.queues.set(scopeId, { queue, off });
    return queue;
  }

  private notify() {
    for (const listener of this.listeners) listener();
  }
}
