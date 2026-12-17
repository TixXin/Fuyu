import { patchLines, type DiffLine } from "./diffView.ts";
import { cleanEditPath, splitEditPath } from "./editsPath.ts";
import { EDIT_TEXT_CAP, endsTruncated, splitPatchByFile, withoutTruncatedMark, type PatchOp } from "./editsPatch.ts";
import type { Message, ToolEdit } from "./MessageView.tsx";
import { cleanTranscriptMessages } from "./messageClean.ts";
import { startsTurn } from "./turns.ts";

export const SESSION_EDITS_ENABLED = false;
export const EDIT_FILES_MAX = 200;
export const EDIT_PER_FILE_MAX = 50;

export type EditScope = "last" | "all";

export type SessionEdit = {
  id: string;
  seq: number;
  timestamp?: number;
  op?: PatchOp;
  lines: DiffLine[];
  added: number;
  removed: number;
  truncated: boolean;
};

export type EditedFile = {
  path: string;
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

type Piece = { path: string; op?: PatchOp; lines: DiffLine[]; truncated: boolean };

function textOf(value: unknown): string | undefined {
  if (typeof value !== "string" || !value) return undefined;
  return value.length > EDIT_TEXT_CAP ? value.slice(0, EDIT_TEXT_CAP) : value;
}

function textLines(text: string | undefined, sign: "+" | "-"): DiffLine[] {
  if (text === undefined) return [];
  const body = withoutTruncatedMark(text);
  return (body.endsWith("\n") ? body.slice(0, -1) : body).split("\n").map((line) => ({ sign, line }));
}

function piecesOf(edit: ToolEdit): Piece[] {
  const path = cleanEditPath(edit.path);
  const patch = textOf(edit.patch);
  if (patch !== undefined) {
    return splitPatchByFile(patch, path)
      .map((part) => ({ path: cleanEditPath(part.path), op: part.op, lines: patchLines(part.patch), truncated: part.truncated }))
      .filter((part) => part.path);
  }
  if (!path) return [];
  const oldText = textOf(edit.oldText);
  const newText = textOf(edit.newText);
  return [{ path, lines: [...textLines(oldText, "-"), ...textLines(newText, "+")], truncated: endsTruncated(oldText) || endsTruncated(newText) }];
}

function failedCalls(messages: readonly Message[]): Set<string> {
  const failed = new Set<string>();
  for (const message of messages) {
    for (const block of message.blocks) if (block.kind === "toolResult" && block.isError && block.callId) failed.add(block.callId);
  }
  return failed;
}

function inOrder(messages: readonly Message[]): readonly Message[] {
  for (let index = 1; index < messages.length; index += 1) {
    if (messages[index].seq < messages[index - 1].seq) return [...messages].sort((a, b) => a.seq - b.seq);
  }
  return messages;
}

function lastTurnStart(messages: readonly Message[]): number {
  for (let index = messages.length - 1; index >= 0; index -= 1) if (startsTurn(messages[index])) return index;
  return 0;
}

function editOf(block: Message["blocks"][number], failed: Set<string>): ToolEdit | undefined {
  if (block.kind === "tool") return block.result?.isError ? undefined : block.edit;
  if (block.kind === "toolUse") return block.callId && failed.has(block.callId) ? undefined : block.edit;
  return undefined;
}

export function collectSessionEdits(messages: readonly Message[] | null | undefined, scope: EditScope): SessionEdits {
  const result: SessionEdits = { files: [], moreFiles: false, editCount: 0, added: 0, removed: 0 };
  if (!messages || messages.length === 0) return result;
  const list = inOrder(cleanTranscriptMessages([...messages]));
  const failed = failedCalls(list);
  const files = new Map<string, EditedFile>();
  for (let m = scope === "last" ? lastTurnStart(list) : 0; m < list.length; m += 1) {
    const message = list[m];
    for (let b = 0; b < message.blocks.length; b += 1) {
      const edit = editOf(message.blocks[b], failed);
      if (!edit || typeof edit !== "object") continue;
      const pieces = piecesOf(edit);
      for (let p = 0; p < pieces.length; p += 1) {
        const piece = pieces[p];
        let file = files.get(piece.path);
        if (!file) {
          if (files.size >= EDIT_FILES_MAX) {
            result.moreFiles = true;
            continue;
          }
          const { name, dir } = splitEditPath(piece.path);
          file = { path: piece.path, name, dir, editCount: 0, added: 0, removed: 0, truncated: false, moreEdits: false, edits: [] };
          files.set(piece.path, file);
        }
        let added = 0;
        let removed = 0;
        for (const line of piece.lines) {
          if (line.sign === "+") added += 1;
          else if (line.sign === "-") removed += 1;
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
          continue;
        }
        file.edits.push({
          id: `${message.id}:${b}:${p}`,
          seq: message.seq,
          ...(typeof message.timestamp === "number" ? { timestamp: message.timestamp } : {}),
          ...(piece.op ? { op: piece.op } : {}),
          lines: piece.lines,
          added,
          removed,
          truncated: piece.truncated,
        });
      }
    }
  }
  result.files = [...files.values()];
  return result;
}

export function shouldShowEditsEntry(edits: SessionEdits | null | undefined, enabled: boolean = SESSION_EDITS_ENABLED): boolean {
  return enabled && Boolean(edits && edits.files.length > 0);
}

export function defaultEditScope(last: SessionEdits, all: SessionEdits): EditScope {
  return last.files.length > 0 || all.files.length === 0 ? "last" : "all";
}
