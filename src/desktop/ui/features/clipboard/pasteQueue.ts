import type { ClipboardHistoryItem, ClipboardSequenceStep } from "./api";
import { toggleQueued } from "./popupKeys.ts";

export type PasteQueue = { keys: readonly string[]; pieces: Readonly<Record<string, string>> };

export type PasteQueueRow = { key: string; text: string; piece: boolean; item?: ClipboardHistoryItem };

export const EMPTY_QUEUE: PasteQueue = Object.freeze({ keys: Object.freeze([]), pieces: Object.freeze({}) });

const PIECE = "piece:";

export function toggleEntry(queue: PasteQueue, id: string): PasteQueue {
  return { ...queue, keys: toggleQueued(queue.keys, id) };
}

export function removeKey(queue: PasteQueue, key: string): PasteQueue {
  if (!queue.keys.includes(key)) return queue;
  const pieces = { ...queue.pieces };
  delete pieces[key];
  return { keys: queue.keys.filter((queued) => queued !== key), pieces };
}

export function moveKey(queue: PasteQueue, key: string, before: string): PasteQueue {
  const from = queue.keys.indexOf(key);
  const to = queue.keys.indexOf(before);
  if (from < 0 || to < 0 || from === to) return queue;
  const keys = [...queue.keys];
  keys.splice(from, 1);
  keys.splice(to, 0, key);
  return { ...queue, keys };
}

export function addPieces(queue: PasteQueue, texts: readonly string[], stamp: number): PasteQueue {
  if (texts.length === 0) return queue;
  const pieces = { ...queue.pieces };
  const keys = texts.map((text, index) => {
    const key = `${PIECE}${stamp}-${index}`;
    pieces[key] = text;
    return key;
  });
  return { keys: [...queue.keys, ...keys], pieces };
}

export function queueRows(queue: PasteQueue, items: readonly ClipboardHistoryItem[]): PasteQueueRow[] {
  const byId = new Map(items.map((item) => [item.id, item]));
  return queue.keys.flatMap((key): PasteQueueRow[] => {
    const piece = queue.pieces[key];
    if (piece !== undefined) return [{ key, text: piece, piece: true }];
    const item = byId.get(key);
    return item ? [{ key, text: item.preview, piece: false, item }] : [];
  });
}

export function queueSteps(rows: readonly PasteQueueRow[]): ClipboardSequenceStep[] {
  return rows.map((row) => (row.item ? { kind: "entry", id: row.item.id } : { kind: "text", text: row.text }));
}

export function queueParts(rows: readonly PasteQueueRow[]): (ClipboardHistoryItem | string)[] {
  return rows.map((row) => row.item ?? row.text);
}
