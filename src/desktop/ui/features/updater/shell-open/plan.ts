import { offersFor, type FileHandlerSource, type HandlerEntry, type Offer } from "./fileHandlers.ts";

export type ShellBatch = { files: string[]; source: FileHandlerSource; rejected: number };

export type BatchPlan =
  | { kind: "unreadable" }
  | { kind: "none"; count: number }
  | { kind: "run"; offer: Offer; files: string[] }
  | { kind: "pick"; offers: Offer[]; files: string[] };

export function planBatch(entries: readonly HandlerEntry[], batch: ShellBatch): BatchPlan {
  if (batch.files.length === 0) return batch.rejected > 0 ? { kind: "unreadable" } : { kind: "none", count: 0 };
  const offers = offersFor(entries, batch.files);
  if (offers.length === 0) return batch.source === "drop" ? { kind: "none", count: 0 } : { kind: "none", count: batch.files.length };
  if (offers.length === 1 && batch.source !== "drop") return { kind: "run", offer: offers[0], files: batch.files };
  return { kind: "pick", offers, files: batch.files };
}
