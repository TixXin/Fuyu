import { useCallback, useMemo, useState } from "react";
import type { ClipboardHistoryItem, ClipboardSequenceStep } from "./api";
import type { MergeSeparator } from "./ClipboardPopupFooter";
import { addPieces, EMPTY_QUEUE, moveKey, queueParts, queueRows, queueSteps, removeKey, toggleEntry, type PasteQueue } from "./pasteQueue";
import { mergedText } from "./popupActions";

const MAX_UNDO = 20;

type Store = { now: PasteQueue; past: readonly PasteQueue[] };

const EMPTY_STORE: Store = { now: EMPTY_QUEUE, past: [] };

export function usePasteQueue(items: readonly ClipboardHistoryItem[], { pasteText, onStart }: { pasteText: (text: string) => void; onStart: (steps: ClipboardSequenceStep[]) => void }) {
  const [store, setStore] = useState<Store>(EMPTY_STORE);
  const [separator, setSeparator] = useState<MergeSeparator>("newline");
  const change = useCallback((next: (queue: PasteQueue) => PasteQueue) => {
    setStore((current) => {
      const queue = next(current.now);
      return queue === current.now ? current : { now: queue, past: [...current.past.slice(1 - MAX_UNDO), current.now] };
    });
  }, []);
  const rows = useMemo(() => queueRows(store.now, items), [store.now, items]);
  const queued = useMemo(() => rows.map((row) => row.key), [rows]);
  const stable = useMemo(() => ({
    toggle: (id: string) => change((queue) => toggleEntry(queue, id)),
    split: (texts: readonly string[]) => change((queue) => addPieces(queue, texts, Date.now())),
    clear: () => change((queue) => (queue.keys.length === 0 ? queue : EMPTY_QUEUE)),
    undo: () => setStore((current) => (current.past.length === 0 ? current : { now: current.past[current.past.length - 1], past: current.past.slice(0, -1) })),
    reset: () => setStore((current) => (current === EMPTY_STORE ? current : EMPTY_STORE)),
  }), [change]);
  const actions = {
    remove: (index: number) => {
      const key = rows[index]?.key;
      if (key !== undefined) change((queue) => removeKey(queue, key));
    },
    move: (from: number, to: number) => {
      const key = rows[from]?.key;
      const before = rows[to]?.key;
      if (key !== undefined && before !== undefined) change((queue) => moveKey(queue, key, before));
    },
    pasteAll: () => {
      const merged = mergedText(queueParts(rows), separator);
      if (merged) pasteText(merged);
    },
    start: () => onStart(queueSteps(rows)),
  };
  return { queued, rows, canUndo: store.past.length > 0, separator, setSeparator, ...stable, ...actions };
}
