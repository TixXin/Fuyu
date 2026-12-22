import type { ExternalDrive, PendingPrompt, PromptAnswer } from "./types.ts";

export interface PromptSyncResult {
  toPrompt: ExternalDrive[];
  removedIds: string[];
  promptCleared: boolean;
}

export class DrivePromptTracker {
  private readonly known = new Set<string>();
  private readonly dismissed = new Set<string>();
  private readonly snoozedUntil = new Map<string, number>();
  private currentPrompt: PendingPrompt | null = null;

  pending(): PendingPrompt | null {
    return this.currentPrompt;
  }

  activate(drive: ExternalDrive, now: number): void {
    this.currentPrompt = { driveId: drive.id, name: drive.name, root: drive.root, promptedAt: now };
  }

  isDismissed(driveId: string): boolean {
    return this.dismissed.has(driveId);
  }

  sync(
    drives: readonly ExternalDrive[],
    options: { initial: boolean; promptOnInsert: boolean; now: number },
  ): PromptSyncResult {
    const presentIds = new Set(drives.map((d) => d.id));
    const removedIds: string[] = [];
    for (const id of [...this.known]) {
      if (!presentIds.has(id)) {
        this.known.delete(id);
        this.dismissed.delete(id);
        this.snoozedUntil.delete(id);
        removedIds.push(id);
      }
    }

    let promptCleared = false;
    if (this.currentPrompt && !presentIds.has(this.currentPrompt.driveId)) {
      this.currentPrompt = null;
      promptCleared = true;
    }

    const toPrompt: ExternalDrive[] = [];
    for (const drive of drives) {
      if (this.known.has(drive.id)) continue;
      this.known.add(drive.id);
      if (options.initial || !options.promptOnInsert || this.dismissed.has(drive.id)) continue;
      toPrompt.push(drive);
      if (!this.currentPrompt) this.activate(drive, options.now);
    }
    return { toPrompt, removedIds, promptCleared };
  }

  respond(driveId: string, answer: PromptAnswer, options: { snoozeMs: number; now: number }): void {
    if (this.currentPrompt?.driveId === driveId) {
      this.currentPrompt = null;
    }
    if (answer === "yes") {
      this.dismissed.delete(driveId);
      this.snoozedUntil.delete(driveId);
      return;
    }
    if (answer === "no") {
      this.dismissed.add(driveId);
      this.snoozedUntil.delete(driveId);
      return;
    }
    this.dismissed.delete(driveId);
    this.snoozedUntil.set(driveId, options.now + options.snoozeMs);
  }

  dueSnooze(
    driveId: string,
    drives: readonly ExternalDrive[],
    options: { promptOnInsert: boolean; now: number },
  ): ExternalDrive | null {
    const until = this.snoozedUntil.get(driveId);
    if (until === undefined || options.now < until) return null;
    this.snoozedUntil.delete(driveId);
    if (!options.promptOnInsert || this.dismissed.has(driveId)) return null;
    const drive = drives.find((d) => d.id === driveId);
    if (!drive) return null;
    if (!this.currentPrompt) this.activate(drive, options.now);
    return drive;
  }
}
