import type { DiffLine } from "./diffView.ts";
import { clipEditPath, editPathKey, fullEditPath, pathTag } from "./editsPath.ts";
import { EDIT_TEXT_CAP, endsTruncated, splitPatchByFile, withoutTruncatedMark, type PatchFormat, type PatchOp } from "./editsPatch.ts";

export const EDIT_LINES_KEPT = 400;

export type EditSource =
  | { kind: "text"; oldText?: string; newText?: string; multi: boolean }
  | { kind: "patch"; body: string; format: PatchFormat };

export type EditSummary = {
  path: string;
  key: string;
  tag: string;
  full?: string;
  from?: string;
  fromTag?: string;
  op?: PatchOp;
  added: number;
  removed: number;
  truncated: boolean;
  source: EditSource;
};

export type Scan = { added: number; removed: number; lines: DiffLine[]; hidden: number };

const MULTI_GAP = "…";
const summaries = new WeakMap<object, EditSummary[]>();

function emptyScan(): Scan {
  return { added: 0, removed: 0, lines: [], hidden: 0 };
}

function lineAt(text: string, pos: number, end: number): string {
  return end > pos && text.charCodeAt(end - 1) === 13 ? text.slice(pos, end - 1) : text.slice(pos, end);
}

function push(scan: Scan, cap: number, sign: DiffLine["sign"], line: string): void {
  if (scan.lines.length < cap) scan.lines.push({ sign, line });
  else scan.hidden += 1;
}

function scanSide(text: string | undefined, sign: "+" | "-", multi: boolean, cap: number, scan: Scan): void {
  if (text === undefined) return;
  let body = withoutTruncatedMark(text);
  if (body.endsWith("\n")) body = body.slice(0, -1);
  if (body === "") return;
  let pos = 0;
  while (pos <= body.length) {
    const next = body.indexOf("\n", pos);
    const end = next < 0 ? body.length : next;
    const line = lineAt(body, pos, end);
    if (multi && line === MULTI_GAP) {
      push(scan, cap, " ", line);
    } else {
      if (sign === "+") scan.added += 1;
      else scan.removed += 1;
      push(scan, cap, sign, line);
    }
    if (next < 0) break;
    pos = next + 1;
  }
}

function scanText(source: Extract<EditSource, { kind: "text" }>, cap: number): Scan {
  const scan = emptyScan();
  scanSide(source.oldText, "-", source.multi, cap, scan);
  scanSide(source.newText, "+", source.multi, cap, scan);
  return scan;
}

function scanPatch(source: Extract<EditSource, { kind: "patch" }>, cap: number): Scan {
  const scan = emptyScan();
  const { body, format } = source;
  let seenHunk = false;
  let pos = 0;
  while (pos <= body.length) {
    const next = body.indexOf("\n", pos);
    const end = next < 0 ? body.length : next;
    const line = lineAt(body, pos, end);
    pos = next < 0 ? body.length + 1 : next + 1;
    if (line === "" || line.startsWith("\\")) continue;
    if (line.startsWith("@@")) {
      seenHunk = true;
      continue;
    }
    const mark = line.charCodeAt(0);
    if (format === "codex") {
      if (line.startsWith("***")) continue;
    } else if (!seenHunk && (line.startsWith("+++ ") || line.startsWith("--- ") || (mark !== 43 && mark !== 45))) {
      continue;
    }
    if (mark === 43) {
      scan.added += 1;
      push(scan, cap, "+", line.slice(1));
    } else if (mark === 45) {
      scan.removed += 1;
      push(scan, cap, "-", line.slice(1));
    } else if (mark === 32) {
      push(scan, cap, " ", line.slice(1));
    }
  }
  return scan;
}

export function scanSummary(summary: EditSummary, cap: number): Scan {
  return summary.source.kind === "patch" ? scanPatch(summary.source, cap) : scanText(summary.source, cap);
}

function textOf(value: unknown): { text: string; cut: boolean } | undefined {
  if (typeof value !== "string" || !value) return undefined;
  return value.length > EDIT_TEXT_CAP ? { text: value.slice(0, EDIT_TEXT_CAP), cut: true } : { text: value, cut: false };
}

function build(edit: Record<string, unknown>, toolName: string): EditSummary[] {
  const rawPath = typeof edit.path === "string" ? edit.path : "";
  const path = clipEditPath(rawPath);
  const patch = textOf(edit.patch);
  if (patch) {
    const parts = splitPatchByFile(patch.text, path);
    return parts.flatMap((part, index) => {
      const partPath = clipEditPath(part.path);
      if (!partPath) return [];
      const partKey = editPathKey(part.path);
      const source: EditSummary["source"] = { kind: "patch", body: part.body, format: part.format };
      const { added, removed } = scanPatch(source, 0);
      const from = part.from ? clipEditPath(part.from) : "";
      const fromTag = part.from ? pathTag(part.from) : "";
      const truncated = part.truncated || (patch.cut && index === parts.length - 1);
      const full = fullEditPath(part.path);
      return [{ path: partPath, key: partKey, tag: pathTag(part.path), ...(full ? { full } : {}), ...(from ? { from, ...(fromTag ? { fromTag } : {}) } : {}), op: part.op, added, removed, truncated, source }];
    });
  }
  if (!path) return [];
  const oldText = textOf(edit.oldText);
  const newText = textOf(edit.newText);
  const source: EditSummary["source"] = { kind: "text", oldText: oldText?.text, newText: newText?.text, multi: toolName === "MultiEdit" };
  const { added, removed } = scanText(source, 0);
  const truncated = Boolean(oldText?.cut || newText?.cut || endsTruncated(oldText?.text) || endsTruncated(newText?.text));
  const full = fullEditPath(rawPath);
  return [{ path, key: editPathKey(rawPath), tag: pathTag(rawPath), ...(full ? { full } : {}), added, removed, truncated, source }];
}

export function summarizeEdit(edit: unknown, toolName: string): EditSummary[] {
  if (!edit || typeof edit !== "object") return [];
  const known = summaries.get(edit);
  if (known) return known;
  const built = build(edit as Record<string, unknown>, toolName);
  summaries.set(edit, built);
  return built;
}
