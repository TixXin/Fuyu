import type { DiffLine } from "./diffView.ts";
import { pathId, splitEditPath } from "./editsPath.ts";
import type { PatchOp } from "./editsPatch.ts";
import { EDIT_LINES_KEPT, scanSummary, summarizeEdit, type EditSummary } from "./editsScan.ts";
import type { Block, Message, ToolEdit } from "./MessageView.tsx";
import { cleanTranscriptMessages } from "./messageClean.ts";
import { startsTurn } from "./turnStart.ts";

export const SESSION_EDITS_ENABLED = true;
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
  fromTag?: string;
  lines: DiffLine[];
  hidden: number;
  added: number;
  removed: number;
  truncated: boolean;
};

export type EditedFile = {
  id: string;
  path: string;
  tag: string;
  full?: string;
  movedFrom?: string;
  movedFromTag?: string;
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

export type CallResult = { failed: boolean; added?: number; removed?: number };
export type EditItem = { block: number; callId?: string; name: string; edit: ToolEdit; inline?: CallResult };
export type EditBatch = { id: string; seq: number; timestamp?: number; items: EditItem[] };
type BlockItems = { items: EditItem[]; results: { callId: string; result: CallResult }[] };
type MessageInfo = BlockItems & { turn: boolean };

const infos = new WeakMap<Message, MessageInfo>();

function countOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 10_000_000 ? value : undefined;
}

function resultOf(block: { isError?: unknown; added?: unknown; removed?: unknown }): CallResult {
  const added = countOf(block.added);
  const removed = countOf(block.removed);
  return { failed: block.isError === true, ...(added !== undefined ? { added } : {}), ...(removed !== undefined ? { removed } : {}) };
}

export function blockItems(blocks: readonly Block[] | undefined): BlockItems {
  const found: BlockItems = { items: [], results: [] };
  if (!Array.isArray(blocks)) return found;
  blocks.forEach((block, index) => {
    if (!block || typeof block !== "object") return;
    if (block.kind === "tool" && block.edit && typeof block.edit === "object") {
      found.items.push({ block: index, name: block.name, edit: block.edit, ...(block.result ? { inline: resultOf(block.result) } : {}) });
    } else if (block.kind === "toolUse" && block.edit && typeof block.edit === "object") {
      found.items.push({ block: index, name: block.name, edit: block.edit, ...(block.callId ? { callId: block.callId } : {}) });
    } else if (block.kind === "toolResult" && block.callId) {
      found.results.push({ callId: block.callId, result: resultOf(block) });
    }
  });
  return found;
}

function infoOf(message: Message): MessageInfo {
  const known = infos.get(message);
  if (known) return known;
  const cleaned = cleanTranscriptMessages([message])[0];
  const info: MessageInfo = { turn: cleaned ? startsTurn(cleaned) : false, ...blockItems(message.blocks) };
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
  if (!Array.isArray(messages) || messages.length === 0) return mergeEdits([], new Map(), expand);
  const list = inOrder(messages);
  const parsed = list.map(infoOf);
  const calls = new Map<string, CallResult>();
  for (const info of parsed) for (const entry of info.results) calls.set(entry.callId, entry.result);
  let first = 0;
  if (scope === "last") {
    first = parsed.length - 1;
    while (first > 0 && !parsed[first].turn) first -= 1;
  }
  const batches: EditBatch[] = [];
  for (let m = first; m < list.length; m += 1) {
    const message = list[m];
    batches.push({ id: message.id, seq: message.seq, ...(typeof message.timestamp === "number" ? { timestamp: message.timestamp } : {}), items: parsed[m].items });
  }
  return mergeEdits(batches, calls, expand);
}

export function mergeEdits(batches: readonly EditBatch[], calls: ReadonlyMap<string, CallResult>, expand: boolean | string): SessionEdits {
  const result: SessionEdits = { files: [], moreFiles: false, editCount: 0, added: 0, removed: 0 };
  const files = new Map<string, EditedFile>();
  const ids = new Set<string>();
  let budget = EDIT_TOTAL_LINES_MAX;
  for (const batch of batches) {
    for (const item of batch.items) {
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
          file = { id, path: piece.path, tag: piece.tag, ...(piece.full ? { full: piece.full } : {}), name, dir, editCount: 0, added: 0, removed: 0, truncated: false, moreEdits: false, edits: [] };
          files.set(piece.key, file);
        }
        const added = exact ? (call?.added as number) : piece.added;
        const removed = exact ? (call?.removed as number) : piece.removed;
        if (piece.from && !file.movedFrom) {
          file.movedFrom = piece.from;
          if (piece.fromTag) file.movedFromTag = piece.fromTag;
        }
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
          id: `${batch.id}:${item.block}:${p}`,
          seq: batch.seq,
          ...(typeof batch.timestamp === "number" ? { timestamp: batch.timestamp } : {}),
          ...(piece.op ? { op: piece.op } : {}),
          ...(piece.from ? { from: piece.from, ...(piece.fromTag ? { fromTag: piece.fromTag } : {}) } : {}),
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

export function entryEdits(messages: readonly Message[] | null | undefined, enabled: boolean = SESSION_EDITS_ENABLED): { scope: EditScope; edits: SessionEdits } | null {
  if (!enabled) return null;
  const all = collectSessionEdits(messages, "all", false);
  if (all.files.length === 0) return { scope: "last", edits: all };
  const last = collectSessionEdits(messages, "last", false);
  const scope = defaultEditScope(last, all);
  return { scope, edits: scope === "last" ? last : all };
}

export function shouldShowEditsEntry(edits: SessionEdits | null | undefined, enabled: boolean = SESSION_EDITS_ENABLED): boolean {
  return enabled && Boolean(edits && edits.files.length > 0);
}

export function defaultEditScope(last: SessionEdits, all: SessionEdits): EditScope {
  return last.files.length > 0 || all.files.length === 0 ? "last" : "all";
}
