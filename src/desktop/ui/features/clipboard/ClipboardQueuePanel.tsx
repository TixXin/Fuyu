import { useRef, useState, type PointerEvent } from "react";
import { CornerDownLeft, GripVertical, X } from "lucide-react";
import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { PRIMARY_KEY } from "../../lib/shortcut/shortcut";
import type { MergeSeparator } from "./ClipboardPopupFooter";
import type { PasteQueueRow } from "./pasteQueue";
import "./ClipboardQueue.css";

const SEPARATORS: readonly MergeSeparator[] = ["newline", "space", "comma"];

const Enter = () => <CornerDownLeft size={10} strokeWidth={2.4} />;

type Drag = { from: number; over: number; pointer: number };

function rowIndexAt(x: number, y: number): number | null {
  const row = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-queue-index]");
  const index = row ? Number(row.dataset.queueIndex) : NaN;
  return Number.isInteger(index) ? index : null;
}

export function ClipboardQueuePanel({ rows, canUndo, separator, onSeparator, onRemove, onMove, onUndo, onClear, onStart, onPasteAll }: {
  rows: readonly PasteQueueRow[];
  canUndo: boolean;
  separator: MergeSeparator;
  onSeparator: (separator: MergeSeparator) => void;
  onRemove: (index: number) => void;
  onMove: (from: number, to: number) => void;
  onUndo: () => void;
  onClear: () => void;
  onStart: () => void;
  onPasteAll: () => void;
}) {
  const t = useTranslation();
  const text = t.clipboard.popup.queue;
  const actions = t.clipboard.popup.actions;
  const [drag, setDrag] = useState<Drag | null>(null);
  const dragRef = useRef<Drag | null>(null);
  const update = (next: Drag | null) => {
    dragRef.current = next;
    setDrag(next);
  };
  const grab = (index: number) => (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    update({ from: index, over: index, pointer: event.pointerId });
  };
  const follow = (event: PointerEvent<HTMLElement>) => {
    const current = dragRef.current;
    if (!current || current.pointer !== event.pointerId) return;
    const over = rowIndexAt(event.clientX, event.clientY);
    if (over !== null && over !== current.over) update({ ...current, over });
  };
  const drop = (event: PointerEvent<HTMLElement>) => {
    const current = dragRef.current;
    if (!current || current.pointer !== event.pointerId) return;
    update(null);
    if (event.type === "pointerup") onMove(current.from, current.over);
  };
  const imageLabel = (row: PasteQueueRow) => (row.item?.kind === "image" ? t.clipboard.imageLabel(row.item.image?.width ?? 0, row.item.image?.height ?? 0) : row.text);

  return (
    <footer className="clipboard-queue" role="region" aria-label={text.label}>
      <div className="clipboard-queue__head">
        <strong role="status">{text.title(rows.length)}</strong>
        {canUndo && (
          <button type="button" tabIndex={-1} className="clipboard-queue__button" onClick={onUndo}>
            <kbd>{PRIMARY_KEY} Z</kbd>{text.undo}
          </button>
        )}
        <button type="button" tabIndex={-1} className="clipboard-queue__button clipboard-queue__end" onClick={onClear}>
          <kbd>Esc</kbd>{text.clear}
        </button>
      </div>
      <ol className="clipboard-queue__list">
        {rows.map((row, index) => {
          const moving = drag?.from === index;
          const target = drag !== null && drag.over === index && drag.from !== index;
          return (
            <li
              key={row.key}
              data-queue-index={index}
              className={`clipboard-queue__row${moving ? " clipboard-queue__row--moving" : ""}${target ? ` clipboard-queue__row--target${drag.from < index ? "-down" : ""}` : ""}`}
            >
              <span
                className="clipboard-queue__grip"
                role="button"
                aria-label={text.grip}
                title={text.grip}
                onPointerDown={grab(index)}
                onPointerMove={follow}
                onPointerUp={drop}
                onPointerCancel={drop}
              >
                <GripVertical size={12} strokeWidth={2} aria-hidden="true" />
              </span>
              <span className="clipboard-queue__number">{index + 1}</span>
              <span className="clipboard-queue__text">{imageLabel(row)}</span>
              {row.piece && <span className="clipboard-queue__piece">{text.piece}</span>}
              <button type="button" tabIndex={-1} className="clipboard-queue__skip" aria-label={text.skip(index + 1)} title={text.skip(index + 1)} onClick={() => onRemove(index)}>
                <X size={11} strokeWidth={2.4} aria-hidden="true" />
              </button>
            </li>
          );
        })}
      </ol>
      <div className="clipboard-queue__foot">
        <button type="button" tabIndex={-1} className="clipboard-queue__button clipboard-queue__start" title={isMacOS ? text.startHintMac : text.startHint} onClick={onStart}>
          <kbd><Enter /></kbd>{text.start}
        </button>
        <span className="clipboard-queue__all">
          <button type="button" tabIndex={-1} className="clipboard-queue__button" onClick={onPasteAll}>
            <kbd>{PRIMARY_KEY} <Enter /></kbd>{text.pasteAll}
          </button>
          <button
            type="button"
            tabIndex={-1}
            className="clipboard-popup__separator"
            onClick={() => onSeparator(SEPARATORS[(SEPARATORS.indexOf(separator) + 1) % SEPARATORS.length])}
          >
            {actions.mergeSeparator[separator]} ▾
          </button>
        </span>
      </div>
    </footer>
  );
}
