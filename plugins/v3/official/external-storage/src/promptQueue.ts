import type { ExternalDrive } from "./types.ts";

export interface PromptQueueDeps {
  schedule(fn: () => void, ms: number): () => void;
  show(drive: ExternalDrive): void;
  cardMs: number;
}

export class PromptQueue {
  private readonly deps: PromptQueueDeps;
  private waiting: ExternalDrive[] = [];
  private current: { id: string; stop: () => void } | null = null;

  constructor(deps: PromptQueueDeps) {
    this.deps = deps;
  }

  push(drives: readonly ExternalDrive[]): void {
    this.waiting.push(...drives);
    this.next();
  }

  finish(driveId: string): void {
    this.waiting = this.waiting.filter((drive) => drive.id !== driveId);
    if (this.current?.id !== driveId) return;
    this.current.stop();
    this.current = null;
    this.next();
  }

  dispose(): void {
    this.waiting = [];
    this.current?.stop();
    this.current = null;
  }

  private next(): void {
    if (this.current) return;
    const drive = this.waiting.shift();
    if (!drive) return;
    this.current = { id: drive.id, stop: this.deps.schedule(() => this.finish(drive.id), this.deps.cardMs) };
    this.deps.show(drive);
  }
}
