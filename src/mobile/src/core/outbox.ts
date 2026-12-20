import type { OutboxAttachment } from "./sessionAttachments.ts";

export type OutboxState = "queued" | "sending" | "held" | "failed";
export type OutboxParams = { text: string } & Record<string, unknown>;
export type OutboxEntry = {
  id: string;
  desktopId: string;
  provider: string;
  sessionId: string;
  params: OutboxParams;
  attachments?: OutboxAttachment[];
  createdAt: number;
  state: OutboxState;
  problem?: string;
  problemCode?: string;
  stopping?: boolean;
  stopFailed?: boolean;
};
export type SendAnswer = { accepted?: boolean; message?: string; errorCode?: string };
export type OutboxSender = (params: OutboxParams, entry: OutboxEntry) => Promise<SendAnswer>;

export type OutboxDeps = {
  sender: (desktopId: string) => OutboxSender | null;
  save: (entries: OutboxEntry[]) => unknown;
  cleanup?: (entries: OutboxEntry[]) => void;
  newId: () => string;
  now?: () => number;
  busy?: (desktopId: string, provider: string, sessionId: string) => boolean;
  locked?: (desktopId: string, provider: string, sessionId: string) => boolean;
};

const TRANSIENT = new Set(["DISCONNECTED", "TIMEOUT"]);
const STATES = new Set<OutboxState>(["queued", "sending", "held", "failed"]);

function codeOf(error: unknown): string {
  const code = (error as { code?: unknown })?.code;
  return typeof code === "string" && code ? code : "FAILED";
}

function validAttachment(value: unknown): value is OutboxAttachment {
  const item = value as OutboxAttachment;
  return (
    typeof item?.id === "string" &&
    typeof item.uri === "string" &&
    typeof item.name === "string" &&
    typeof item.bytes === "number" &&
    typeof item.mime === "string" &&
    (item.kind === "image" || item.kind === "file")
  );
}

function validEntry(value: unknown): value is OutboxEntry {
  const entry = value as OutboxEntry;
  if (
    typeof entry?.id !== "string" ||
    typeof entry.desktopId !== "string" ||
    typeof entry.provider !== "string" ||
    typeof entry.sessionId !== "string" ||
    typeof entry.params?.text !== "string" ||
    typeof entry.createdAt !== "number" ||
    !STATES.has(entry.state)
  ) {
    return false;
  }
  if (entry.attachments !== undefined) {
    if (!Array.isArray(entry.attachments) || !entry.attachments.every(validAttachment)) return false;
  }
  return true;
}

export class Outbox {
  private list: OutboxEntry[] = [];
  private listeners = new Set<() => void>();
  private running = new Map<string, Promise<void>>();
  private saving: Promise<void> = Promise.resolve();
  private again = new Set<string>();
  private readonly deps: OutboxDeps;

  constructor(deps: OutboxDeps) {
    this.deps = deps;
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  entries = (): readonly OutboxEntry[] => this.list;

  forSession(desktopId: string, provider: string, sessionId: string): OutboxEntry[] {
    return this.list.filter((entry) => entry.desktopId === desktopId && entry.provider === provider && entry.sessionId === sessionId);
  }

  dropDesktop(desktopId: string): void {
    this.again.delete(desktopId);
    const removed = this.list.filter((entry) => entry.desktopId === desktopId);
    if (!removed.length) return;
    this.list = this.list.filter((entry) => entry.desktopId !== desktopId);
    this.deps.cleanup?.(removed);
    this.changed();
  }

  restore(saved: unknown): void {
    if (!Array.isArray(saved)) return;
    const known = new Set(this.list.map((entry) => entry.id));
    const restored = saved.filter(validEntry).filter((entry) => !known.has(entry.id)).map((entry): OutboxEntry => ({ ...entry, state: entry.state === "failed" ? "failed" : "held" }));
    if (!restored.length) return;
    this.list = [...restored, ...this.list];
    this.changed();
  }

  async submit(
    ref: { desktopId: string; provider: string; sessionId: string },
    params: OutboxParams,
    attachments?: OutboxAttachment[],
  ): Promise<OutboxEntry | null> {
    const { desktopId } = ref;
    if (!desktopId) return null;
    const id = this.deps.newId();
    const cleanAttachments = attachments?.length ? attachments.map((item) => ({ ...item })) : undefined;
    const entry: OutboxEntry = {
      id,
      desktopId,
      provider: ref.provider,
      sessionId: ref.sessionId,
      params: { ...params, provider: ref.provider, sessionId: ref.sessionId, clientId: id },
      ...(cleanAttachments ? { attachments: cleanAttachments } : {}),
      createdAt: (this.deps.now ?? Date.now)(),
      state: "queued",
    };
    this.list = [...this.list, entry];
    this.changed();
    await this.saving;
    await this.flush(desktopId);
    await this.saving;
    return this.list.find((item) => item.id === id) ?? null;
  }

  waitSaved(): Promise<void> {
    return this.saving;
  }

  confirm(id: string): Promise<void> {
    return this.requeue(id, "held");
  }

  retry(id: string): Promise<void> {
    return this.requeue(id, "failed");
  }

  cancel(id: string): boolean {
    const entry = this.list.find((item) => item.id === id);
    if (!entry || entry.state === "sending") return false;
    this.list = this.list.filter((item) => item.id !== id);
    this.deps.cleanup?.([entry]);
    this.changed();
    void this.flush(entry.desktopId);
    return true;
  }

  flush(desktopId?: string): Promise<void> {
    if (desktopId !== undefined) return this.flushDesktop(desktopId);
    const desktops = new Set<string>(this.running.keys());
    for (const entry of this.list) {
      if (entry.state === "queued") desktops.add(entry.desktopId);
    }
    if (!desktops.size) return Promise.resolve();
    return Promise.all([...desktops].map((id) => this.flushDesktop(id))).then(() => undefined);
  }

  private flushDesktop(desktopId: string): Promise<void> {
    const active = this.running.get(desktopId);
    if (active) {
      this.again.add(desktopId);
      return active;
    }
    const task = (async () => {
      do {
        this.again.delete(desktopId);
        await this.drainDesktop(desktopId);
      } while (this.again.has(desktopId));
    })().finally(() => {
      this.running.delete(desktopId);
    });
    this.running.set(desktopId, task);
    return task;
  }

  waitsForTurn(entry: Pick<OutboxEntry, "desktopId" | "provider" | "sessionId"> & { params?: OutboxParams }): boolean {
    if (entry.params?.steer === true) return false;
    return this.deps.busy?.(entry.desktopId, entry.provider, entry.sessionId) === true;
  }

  steer(id: string): Promise<void> {
    const target = this.list.find((item) => item.id === id);
    if (!target || target.state !== "queued") return Promise.resolve();
    const upTo = this.list.indexOf(target);
    const ids = this.list
      .filter((item, at) => at <= upTo && item.state === "queued" && item.desktopId === target.desktopId && item.provider === target.provider && item.sessionId === target.sessionId)
      .map((item) => item.id);
    for (const each of ids) {
      const entry = this.list.find((item) => item.id === each);
      if (entry) this.patch(each, { params: { ...entry.params, steer: true }, stopping: undefined, stopFailed: undefined });
    }
    return this.flush(target.desktopId);
  }

  markStopping(id: string): void {
    const entry = this.list.find((item) => item.id === id);
    if (entry?.state === "queued") this.patch(id, { stopping: true, stopFailed: undefined });
  }

  stopTimedOut(id: string): void {
    const entry = this.list.find((item) => item.id === id);
    if (entry?.state === "queued" && entry.stopping && this.waitsForTurn(entry)) this.patch(id, { stopping: undefined, stopFailed: true });
  }

  waitsForUnlock(entry: Pick<OutboxEntry, "desktopId" | "provider" | "sessionId">): boolean {
    return this.deps.locked?.(entry.desktopId, entry.provider, entry.sessionId) === true;
  }

  notify(): void {
    if (!this.list.length) return;
    this.list = [...this.list];
    for (const listener of this.listeners) listener();
  }

  private requeue(id: string, from: OutboxState): Promise<void> {
    const entry = this.list.find((item) => item.id === id);
    if (!entry || entry.state !== from) return Promise.resolve();
    this.patch(id, { state: "queued", problem: undefined, problemCode: undefined });
    return this.flush(entry.desktopId);
  }

  private nextReady(desktopId: string): OutboxEntry | null {
    const blocked = new Set<string>();
    for (const entry of this.list) {
      if (entry.desktopId !== desktopId) continue;
      const key = `${entry.provider}\u0000${entry.sessionId}`;
      if (blocked.has(key)) continue;
      if (entry.state === "queued" && !this.waitsForTurn(entry) && !this.waitsForUnlock(entry)) return entry;
      blocked.add(key);
    }
    return null;
  }

  private async drainDesktop(desktopId: string): Promise<void> {
    for (;;) {
      const send = this.deps.sender(desktopId);
      const next = send ? this.nextReady(desktopId) : null;
      if (!next || !send) return;
      this.patch(next.id, { state: "sending" });
      try {
        const answer = await send(next.params, next);
        if (!this.has(next.id)) continue;
        if (answer?.accepted === true) this.remove(next.id);
        else this.patch(next.id, { state: "failed", problem: answer?.message || answer?.errorCode || "FAILED", ...(answer?.errorCode ? { problemCode: answer.errorCode } : {}) });
      } catch (error) {
        if (!this.has(next.id)) continue;
        const code = codeOf(error);
        if (TRANSIENT.has(code)) {
          this.patch(next.id, { state: "queued" });
          return;
        }
        this.patch(next.id, { state: "failed", problem: code, problemCode: code });
      }
    }
  }

  private has(id: string): boolean {
    return this.list.some((entry) => entry.id === id);
  }

  private patch(id: string, change: Partial<OutboxEntry>) {
    if (!this.has(id)) return;
    this.list = this.list.map((entry) => {
      if (entry.id !== id) return entry;
      const next = { ...entry, ...change };
      if (next.problem === undefined) delete next.problem;
      if (next.problemCode === undefined) delete next.problemCode;
      if (next.stopping === undefined) delete next.stopping;
      if (next.stopFailed === undefined) delete next.stopFailed;
      return next;
    });
    this.changed();
  }

  private remove(id: string) {
    const removed = this.list.find((entry) => entry.id === id);
    if (!removed) return;
    this.list = this.list.filter((entry) => entry.id !== id);
    this.deps.cleanup?.([removed]);
    this.changed();
  }

  private changed() {
    const snapshot = this.list.map((entry) => (entry.state === "sending" ? { ...entry, state: "queued" as const } : entry));
    let pending: Promise<void>;
    try {
      pending = Promise.resolve(this.deps.save(snapshot)).then(() => undefined, () => undefined);
    } catch {
      pending = Promise.resolve();
    }
    this.saving = this.saving.then(() => pending, () => pending);
    for (const listener of this.listeners) listener();
  }
}
