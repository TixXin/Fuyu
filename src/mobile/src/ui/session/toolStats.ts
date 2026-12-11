import type { ToolResultBlock } from "./MessageView.tsx";
import type { EditDiff } from "./toolLabel.ts";

export type DiffCounts = { added: number; removed: number };

const isCount = (value: unknown): value is number => typeof value === "number" && Number.isInteger(value) && value >= 0;

export function diffCounts(result: Pick<ToolResultBlock, "added" | "removed"> | undefined, guess: EditDiff | null): DiffCounts | null {
  if (result && isCount(result.added) && isCount(result.removed)) return { added: result.added, removed: result.removed };
  return guess ? { added: guess.added.length, removed: guess.removed.length } : null;
}
