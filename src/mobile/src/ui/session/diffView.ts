import type { ToolBlock } from "./MessageView.tsx";
import { editDiff } from "./toolLabel.ts";
import { diffCounts, type DiffCounts } from "./toolStats.ts";

export type DiffLine = { sign: "+" | "-" | " "; line: string };

const PATCH_META = /^(\*\*\* |@@|\+\+\+ |--- |diff --git|index )/;

export function patchLines(patch: string): DiffLine[] {
  const out: DiffLine[] = [];
  for (const line of patch.split("\n")) {
    if (PATCH_META.test(line)) continue;
    if (line.startsWith("+")) out.push({ sign: "+", line: line.slice(1) });
    else if (line.startsWith("-")) out.push({ sign: "-", line: line.slice(1) });
    else if (line.startsWith(" ")) out.push({ sign: " ", line: line.slice(1) });
  }
  return out;
}

export function blockDiff(block: Pick<ToolBlock, "input" | "edit">): DiffLine[] | null {
  const edit = block.edit;
  if (edit?.patch) return patchLines(edit.patch);
  if (edit && (edit.oldText !== undefined || edit.newText !== undefined)) {
    const removed = edit.oldText ? edit.oldText.split("\n") : [];
    const added = edit.newText ? edit.newText.split("\n") : [];
    return [...removed.map((line) => ({ sign: "-" as const, line })), ...added.map((line) => ({ sign: "+" as const, line }))];
  }
  const guess = editDiff(block.input);
  if (!guess) return null;
  return [...guess.removed.map((line) => ({ sign: "-" as const, line })), ...guess.added.map((line) => ({ sign: "+" as const, line }))];
}

export function diffBlocks(added: number, removed: number, slots = 5): ("+" | "-" | " ")[] {
  const total = added + removed;
  if (total === 0) return Array.from({ length: slots }, () => " ");
  let plus = Math.round((slots * added) / total);
  if (added > 0 && plus === 0) plus = 1;
  if (removed > 0 && plus === slots) plus = slots - 1;
  return Array.from({ length: slots }, (_, index) => (index < plus ? "+" : "-"));
}

export function patchCounts(patch: string | undefined): DiffCounts | null {
  if (!patch) return null;
  let added = 0;
  let removed = 0;
  for (const line of patchLines(patch)) {
    if (line.sign === "+") added += 1;
    else if (line.sign === "-") removed += 1;
  }
  return { added, removed };
}

export function toolCounts(block: Pick<ToolBlock, "input" | "edit" | "result">): DiffCounts | null {
  return diffCounts(block.result, block.edit?.patch ? null : editDiff(block.input)) ?? patchCounts(block.edit?.patch);
}
