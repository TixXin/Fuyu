import { blockDiff, toolCounts, type DiffLine } from "./diffView.ts";
import { clipEditPath, pathTag, splitEditPath } from "./editsPath.ts";
import { EDIT_LINES_KEPT, summarizeEdit } from "./editsScan.ts";
import type { Block, ToolBlock } from "./MessageView.tsx";
import { blockItems, EDIT_PER_FILE_MAX, mergeEdits, type CallResult } from "./sessionEdits.ts";
import { toolLabel } from "./toolLabel.ts";

export type FileChange = {
  id: string;
  path: string;
  tag: string;
  name: string;
  dir: string;
  added: number;
  removed: number;
  editCount: number;
  legacy: ToolBlock[];
};

export type FileChangeEdit = { id: string; lines: DiffLine[]; hidden: number; added: number; removed: number };

const LEGACY_PREFIX = "legacy:";

export function editPath(block: ToolBlock): string | null {
  if (block.edit?.path) return block.edit.path;
  const label = toolLabel(block.name, block.input);
  if (label.verb !== "toolEdited" && label.verb !== "toolWrote") return null;
  try {
    const record = block.input ? (JSON.parse(block.input) as Record<string, unknown>) : null;
    const path = record?.file_path ?? record?.path ?? record?.filePath ?? record?.target_file ?? record?.notebook_path;
    return typeof path === "string" && path ? path : label.target;
  } catch {
    return label.target;
  }
}

function callsOf(results: readonly { callId: string; result: CallResult }[]): Map<string, CallResult> {
  return new Map(results.map((entry) => [entry.callId, entry.result]));
}

function legacySteps(steps: readonly Block[]): { path: string; tag: string; step: ToolBlock }[] {
  const found: { path: string; tag: string; step: ToolBlock }[] = [];
  for (const step of steps) {
    if (step.kind !== "tool" || step.result?.isError) continue;
    if (step.edit && summarizeEdit(step.edit, step.name).length > 0) continue;
    const path = editPath(step);
    if (path) found.push({ path: clipEditPath(path), tag: pathTag(path), step });
  }
  return found;
}

export function fileChanges(steps: readonly Block[]): FileChange[] {
  const { items, results } = blockItems(steps);
  const merged = mergeEdits([{ id: "turn", seq: 0, items }], callsOf(results), false);
  const files: FileChange[] = merged.files.map((file) => ({
    id: file.id,
    path: file.path,
    tag: file.tag,
    name: file.name,
    dir: file.dir,
    added: file.added,
    removed: file.removed,
    editCount: file.editCount,
    legacy: [],
  }));
  const byPath = new Map(files.map((file) => [file.path, file]));
  for (const { path, tag, step } of legacySteps(steps)) {
    let file = byPath.get(path);
    if (!file) {
      const { name, dir } = splitEditPath(path);
      file = { id: `${LEGACY_PREFIX}${path}`, path, tag, name, dir, added: 0, removed: 0, editCount: 0, legacy: [] };
      byPath.set(path, file);
      files.push(file);
    }
    const counts = toolCounts(step);
    file.added += counts?.added ?? 0;
    file.removed += counts?.removed ?? 0;
    file.editCount += 1;
    file.legacy.push(step);
  }
  return files;
}

export function expandFileChange(steps: readonly Block[], file: FileChange): FileChangeEdit[] {
  const edits: FileChangeEdit[] = [];
  if (!file.id.startsWith(LEGACY_PREFIX)) {
    const { items, results } = blockItems(steps);
    const merged = mergeEdits([{ id: "turn", seq: 0, items }], callsOf(results), file.id);
    for (const edit of merged.files.find((item) => item.id === file.id)?.edits ?? []) {
      edits.push({ id: edit.id, lines: edit.lines, hidden: edit.hidden, added: edit.added, removed: edit.removed });
    }
  }
  file.legacy.slice(0, Math.max(0, EDIT_PER_FILE_MAX - edits.length)).forEach((step, index) => {
    const all = blockDiff(step) ?? [];
    const counts = toolCounts(step);
    edits.push({
      id: `legacy:${index}`,
      lines: all.length > EDIT_LINES_KEPT ? all.slice(0, EDIT_LINES_KEPT) : all,
      hidden: Math.max(0, all.length - EDIT_LINES_KEPT),
      added: counts?.added ?? 0,
      removed: counts?.removed ?? 0,
    });
  });
  return edits;
}
