import { offersFor, type FileHandlerSource, type HandlerEntry, type Offer } from "./fileHandlers.ts";

export type ShellBatch = {
  files: string[];
  directories?: string[];
  source: FileHandlerSource;
  rejected: number;
  canSaveToShelf?: boolean;
};

export type BatchPlan =
  | { kind: "unreadable" }
  | { kind: "none"; count: number }
  | { kind: "run"; offer: Offer; files: string[]; directories: string[] }
  | { kind: "pick"; offers: Offer[]; files: string[]; directories: string[]; canSaveToShelf: boolean };

export function planBatch(entries: readonly HandlerEntry[], batch: ShellBatch): BatchPlan {
  if (batch.files.length === 0) return batch.rejected > 0 ? { kind: "unreadable" } : { kind: "none", count: 0 };
  const directories = batch.directories ?? [];
  const offers = offersFor(entries, batch.files, directories.length > 0 ? { directories: new Set(directories) } : undefined);
  if (offers.length === 0) return batch.source === "drop" ? { kind: "none", count: 0 } : { kind: "none", count: batch.files.length };
  if (offers.length === 1 && batch.source !== "drop") return { kind: "run", offer: offers[0], files: batch.files, directories };
  return { kind: "pick", offers, files: batch.files, directories, canSaveToShelf: batch.canSaveToShelf === true };
}
