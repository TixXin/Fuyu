import { useRef, useState, type PointerEvent } from "react";
import { CopyIcon, CutIcon, EntryIcon, GripIcon, OpenIcon, RenameIcon, RevealIcon, ShelfIcon, TrashIcon } from "./icons.tsx";
import type { textFor } from "./text.ts";
import { formatBytes, type StorageEntry } from "./types.ts";

type Copy = ReturnType<typeof textFor>;

const DRAG_THRESHOLD_PX = 6;

export function EntryRow({
  entry,
  copy,
  canDragOut,
  confirmDelete,
  isCut,
  onNavigate,
  onOpen,
  onReveal,
  onRename,
  onCopy,
  onCut,
  onDelete,
  onDragOut,
  onSendToShelf,
}: {
  entry: StorageEntry;
  copy: Copy;
  canDragOut: boolean;
  confirmDelete: boolean;
  isCut: boolean;
  onNavigate: (path: string) => void;
  onOpen: (path: string) => void;
  onReveal: (path: string) => void;
  onRename: (path: string, nextName: string) => void;
  onCopy: (path: string, isDir: boolean) => void;
  onCut: (path: string, isDir: boolean) => void;
  onDelete: (path: string) => void;
  onDragOut: (path: string) => void;
  onSendToShelf: (path: string) => void;
}) {
  const [renaming, setRenaming] = useState(false);
  const [draft, setDraft] = useState(entry.name);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const dragOrigin = useRef<{ x: number; y: number; started: boolean } | null>(null);

  const onGripDown = (event: PointerEvent<HTMLElement>) => {
    if (!canDragOut || event.button !== 0) return;
    dragOrigin.current = { x: event.clientX, y: event.clientY, started: false };
    event.currentTarget.setPointerCapture(event.pointerId);
  };

  const onGripMove = (event: PointerEvent<HTMLElement>) => {
    const origin = dragOrigin.current;
    if (!origin || origin.started) return;
    if (Math.hypot(event.clientX - origin.x, event.clientY - origin.y) < DRAG_THRESHOLD_PX) return;
    origin.started = true;
    try {
      event.currentTarget.releasePointerCapture(event.pointerId);
    } catch {
      void 0;
    }
    onDragOut(entry.path);
  };

  const onGripEnd = () => {
    dragOrigin.current = null;
  };

  const commitRename = () => {
    const clean = draft.trim();
    setRenaming(false);
    if (clean && clean !== entry.name) onRename(entry.path, clean);
  };

  const handleDeleteClick = () => {
    if (!confirmDelete || confirmingDelete) {
      setConfirmingDelete(false);
      onDelete(entry.path);
      return;
    }
    setConfirmingDelete(true);
  };

  return (
    <li className={isCut ? "fuyu-ext__row is-cut" : "fuyu-ext__row"}>
      {canDragOut && (
        <span
          className="fuyu-ext__grip"
          title={copy.dragTip}
          aria-label={copy.dragTip}
          onPointerDown={onGripDown}
          onPointerMove={onGripMove}
          onPointerUp={onGripEnd}
          onPointerCancel={onGripEnd}
        >
          <GripIcon />
        </span>
      )}

      {renaming ? (
        <div className="fuyu-ext__rename">
          <input
            className="fuyu-ext__rename-input"
            value={draft}
            autoFocus
            aria-label={copy.rename}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") commitRename();
              if (e.key === "Escape") {
                setDraft(entry.name);
                setRenaming(false);
              }
            }}
          />
          <button type="button" className="fuyu-ext__pill is-primary" onClick={commitRename}>
            {copy.save}
          </button>
          <button
            type="button"
            className="fuyu-ext__pill"
            onClick={() => {
              setDraft(entry.name);
              setRenaming(false);
            }}
          >
            {copy.cancel}
          </button>
        </div>
      ) : (
        <>
          <button
            type="button"
            className="fuyu-ext__main"
            title={entry.name}
            onClick={() => (entry.isDir ? onNavigate(entry.path) : onOpen(entry.path))}
          >
            <EntryIcon kind={entry.kind} />
            <span className="fuyu-ext__name">{entry.name}</span>
            {!entry.isDir && <span className="fuyu-ext__size">{formatBytes(entry.size)}</span>}
          </button>

          <div className="fuyu-ext__row-actions">
            {confirmingDelete ? (
              <>
                <button type="button" className="fuyu-ext__pill is-danger" onClick={handleDeleteClick}>
                  {copy.confirmDelete}
                </button>
                <button type="button" className="fuyu-ext__pill" onClick={() => setConfirmingDelete(false)}>
                  {copy.cancel}
                </button>
              </>
            ) : (
              <>
                {!entry.isDir && (
                  <button
                    type="button"
                    className="fuyu-ext__act"
                    title={copy.open}
                    aria-label={copy.open}
                    onClick={() => onOpen(entry.path)}
                  >
                    <OpenIcon />
                  </button>
                )}
                <button
                  type="button"
                  className="fuyu-ext__act"
                  title={copy.reveal}
                  aria-label={copy.reveal}
                  onClick={() => onReveal(entry.path)}
                >
                  <RevealIcon />
                </button>
                <button
                  type="button"
                  className="fuyu-ext__act"
                  title={copy.rename}
                  aria-label={copy.rename}
                  onClick={() => {
                    setDraft(entry.name);
                    setRenaming(true);
                  }}
                >
                  <RenameIcon />
                </button>
                <button
                  type="button"
                  className="fuyu-ext__act"
                  title={copy.copy}
                  aria-label={copy.copy}
                  onClick={() => onCopy(entry.path, entry.isDir)}
                >
                  <CopyIcon />
                </button>
                <button
                  type="button"
                  className="fuyu-ext__act"
                  title={copy.cut}
                  aria-label={copy.cut}
                  onClick={() => onCut(entry.path, entry.isDir)}
                >
                  <CutIcon />
                </button>
                {canDragOut && (
                  <button
                    type="button"
                    className="fuyu-ext__act"
                    title={copy.sendToShelf}
                    aria-label={copy.sendToShelf}
                    onClick={() => onSendToShelf(entry.path)}
                  >
                    <ShelfIcon />
                  </button>
                )}
                <button
                  type="button"
                  className="fuyu-ext__act is-danger"
                  title={copy.delete}
                  aria-label={copy.delete}
                  onClick={handleDeleteClick}
                >
                  <TrashIcon />
                </button>
              </>
            )}
          </div>
        </>
      )}
    </li>
  );
}
