import type { DiffLine } from "./diffView.ts";
import { pathId, splitEditPath } from "./editsPath.ts";
import type { PatchOp } from "./editsPatch.ts";
import { EDIT_LINES_KEPT, scanSummary, summarizeEdit, type EditSummary } from "./editsScan.ts";
import type { Message, ToolEdit } from "./MessageView.tsx";
import { cleanTranscriptMessages } from "./messageClean.ts";
import { startsTurn } from "./turns.ts";

export const SESSION_EDITS_ENABLED = false;
export const EDIT_FILES_MAX = 200;
export const EDIT_PER_FILE_MAX = 50;
export const EDIT_TOTAL_LINES_MAX = 20_000;

export type EditScope = "last" | "all";

export type SessionEdit = {
  id: string;
  seq: number;
  timestamp?: number;
  op?: PatchOp;
  from?: string;
  lines: DiffLine[];
  hidden: number;
  added: number;
  removed: number;
  truncated: boolean;
};

export type EditedFile = {
  id: string;
  path: string;
  cut: boolean;
  movedFrom?: string;
  name: string;
  dir: string;
  editCount: number;
  added: number;
  removed: number;
  truncated: boolean;
  moreEdits: boolean;
  edits: SessionEdit[];
};

export type SessionEdits = {
  files: EditedFile[];
  moreFiles: boolean;
  editCount: number;
  added: number;
  removed: number;
};

type CallResult = { failed: boolean; added?: number; removed?: number };
type Item = { block: number; callId?: string; name: string; edit: ToolEdit; inline?: CallResult };
type MessageInfo = { turn: boolean; items: Item[]; results: { callId: string; result: CallResult }[] };

const infos = new WeakMap<Message, MessageInfo>();

function countOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 10_000_000 ? value : undefined;
}

function resultOf(block: { isError?: unknown; added?: unknown; removed?: unknown }): CallResult {
  const added = countOf(block.added);
  const removed = countOf(block.removed);
  return { failed: block.isError === true, ...(added !== undefined ? { added } : {}), ...(removed !== undefined ? { removed } : {}) };
}

function infoOf(message: Message): MessageInfo {
  const known = infos.get(message);
  if (known) return known;
  const cleaned = cleanTranscriptMessages([message])[0];
  const info: MessageInfo = { turn: cleaned ? startsTurn(cleaned) : false, items: [], results: [] };
  const blocks = Array.isArray(message.blocks) ? message.blocks : [];
  blocks.forEach((block, index) => {
    if (!block || typeof block !== "object") return;
    if (block.kind === "tool" && block.edit && typeof block.edit === "object") {
      info.items.push({ block: index, name: block.name, edit: block.edit, ...(block.result ? { inline: resultOf(block.result) } : {}) });
    } else if (block.kind === "toolUse" && block.edit && typeof block.edit === "object") {
      info.items.push({ block: index, name: block.name, edit: block.edit, ...(block.callId ? { callId: block.callId } : {}) });
    } else if (block.kind === "toolResult" && block.callId) {
      info.results.push({ callId: block.callId, result: resultOf(block) });
    }
  });
  infos.set(message, info);
  return info;
}

function inOrder(messages: readonly Message[]): readonly Message[] {
  for (let index = 1; index < messages.length; index += 1) {
    if (messages[index].seq < messages[index - 1].seq) return [...messages].sort((a, b) => a.seq - b.seq);
  }
  return messages;
}

export function collectSessionEdits(messages: readonly Message[] | null | undefined, scope: EditScope, expand: boolean | string = true): SessionEdits {
  const result: SessionEdits = { files: [], moreFiles: false, editCount: 0, added: 0, removed: 0 };
  if (!Array.isArray(messages) || messages.length === 0) return result;
  const list = inOrder(messages);
  const parsed = list.map(infoOf);
  const calls = new Map<string, CallResult>();
  for (const info of parsed) for (const entry of info.results) calls.set(entry.callId, entry.result);
  let first = 0;
  if (scope === "last") {
    first = parsed.length - 1;
    while (first > 0 && !parsed[first].turn) first -= 1;
  }
  const files = new Map<string, EditedFile>();
  const ids = new Set<string>();
  let budget = EDIT_TOTAL_LINES_MAX;
  for (let m = first; m < list.length; m += 1) {
    const message = list[m];
    for (const item of parsed[m].items) {
      const call = item.inline ?? (item.callId ? calls.get(item.callId) : undefined);
      if (call?.failed) continue;
      const pieces = summarizeEdit(item.edit, item.name);
      const exact = pieces.length === 1 && call?.added !== undefined && call?.removed !== undefined;
      pieces.forEach((piece, p) => {
        let file = files.get(piece.key);
        if (!file) {
          if (files.size >= EDIT_FILES_MAX) {
            result.moreFiles = true;
            return;
          }
          const { name, dir } = splitEditPath(piece.path);
          let id = pathId(piece.key);
          for (let n = 1; ids.has(id); n += 1) id = `${pathId(piece.key)}-${n}`;
          ids.add(id);
          file = { id, path: piece.path, cut: piece.cut, name, dir, editCount: 0, added: 0, removed: 0, truncated: false, moreEdits: false, edits: [] };
          files.set(piece.key, file);
        }
        const added = exact ? (call?.added as number) : piece.added;
        const removed = exact ? (call?.removed as number) : piece.removed;
        if (piece.from && !file.movedFrom) file.movedFrom = piece.from;
        file.editCount += 1;
        file.added += added;
        file.removed += removed;
        file.truncated = file.truncated || piece.truncated;
        result.editCount += 1;
        result.added += added;
        result.removed += removed;
        if (file.edits.length >= EDIT_PER_FILE_MAX) {
          file.moreEdits = true;
          return;
        }
        const wanted = expand === true || expand === file.id;
        const shown = wanted ? shownLines(piece, expand === true ? Math.min(EDIT_LINES_KEPT, budget) : EDIT_LINES_KEPT) : { lines: [], hidden: 0 };
        if (expand === true) budget -= shown.lines.length;
        file.edits.push({
          id: `${message.id}:${item.block}:${p}`,
          seq: message.seq,
          ...(typeof message.timestamp === "number" ? { timestamp: message.timestamp } : {}),
          ...(piece.op ? { op: piece.op } : {}),
          ...(piece.from ? { from: piece.from } : {}),
          lines: shown.lines,
          hidden: shown.hidden,
          added,
          removed,
          truncated: piece.truncated,
        });
      });
    }
  }
  result.files = [...files.values()];
  return result;
}

function shownLines(piece: EditSummary, cap: number): { lines: DiffLine[]; hidden: number } {
  if (cap <= 0) return { lines: [], hidden: piece.added + piece.removed };
  const scan = scanSummary(piece, cap);
  return { lines: scan.lines, hidden: scan.hidden };
}

export function editsForEntry(messages: readonly Message[] | null | undefined, enabled: boolean = SESSION_EDITS_ENABLED): SessionEdits | null {
  return enabled ? collectSessionEdits(messages, "all", false) : null;
}

export function shouldShowEditsEntry(edits: SessionEdits | null | undefined, enabled: boolean = SESSION_EDITS_ENABLED): boolean {
  return enabled && Boolean(edits && edits.files.length > 0);
}

export function defaultEditScope(last: SessionEdits, all: SessionEdits): EditScope {
  return last.files.length > 0 || all.files.length === 0 ? "last" : "all";
}
