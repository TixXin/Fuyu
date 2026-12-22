import { useState, type KeyboardEvent } from "react";
import { ArrowUp, Pencil, X } from "lucide-react";
import { useTranslation } from "../../i18n";
import type { QueuedQuestion } from "./conversation.ts";
import { isImeKey } from "../../lib/imeKey";

export function AskQueueView({
  queue,
  busy,
  onUpdate,
  onEdit,
  onRemove,
  onSendNow,
}: {
  queue: readonly QueuedQuestion[];
  busy: boolean;
  onUpdate: (id: number, text: string) => boolean;
  onEdit: (id: number | null) => void;
  onRemove: (id: number) => void;
  onSendNow: (id: number) => void;
}) {
  const t = useTranslation().ai.ask;
  const [editingId, setEditingId] = useState<number | null>(null);
  const [draft, setDraft] = useState("");

  if (queue.length === 0) return null;

  const edit = (id: number | null) => {
    setEditingId(id);
    onEdit(id);
  };
  const commit = (id: number) => {
    if (onUpdate(id, draft)) edit(null);
  };

  const onEditKey = (id: number) => (event: KeyboardEvent<HTMLInputElement>) => {
    if (isImeKey(event)) return;
    if (event.key === "Enter") {
      event.preventDefault();
      commit(id);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      edit(null);
    }
  };

  return (
    <div className="ask-panel__queue" role="list" aria-label={t.queuedTag}>
      {queue.map((item) => {
        const editing = editingId === item.id;
        return (
          <div key={item.id} className="ask-panel__queue-item" role="listitem">
            <span className="ask-panel__queue-tag">{t.queuedTag}</span>
            {editing ? (
              <div className="ask-panel__edit">
                <input
                  className="ask-panel__edit-input"
                  type="text"
                  value={draft}
                  aria-label={t.editQueued}
                  autoFocus
                  onChange={(event) => setDraft(event.target.value)}
                  onKeyDown={onEditKey(item.id)}
                />
                <button type="button" className="ask-panel__edit-btn ask-panel__edit-btn--primary" onClick={() => commit(item.id)}>
                  {t.save}
                </button>
                <button type="button" className="ask-panel__edit-btn" onClick={() => edit(null)}>
                  {t.cancel}
                </button>
              </div>
            ) : (
              <>
                <span className="ask-panel__queue-text" title={item.text}>{item.text}</span>
                <div className="ask-panel__queue-actions">
                  {!busy && (
                    <button
                      type="button"
                      className="ask-panel__mini-btn"
                      aria-label={t.sendQueued}
                      title={t.sendQueued}
                      onClick={() => onSendNow(item.id)}
                    >
                      <ArrowUp size={12} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
                    </button>
                  )}
                  <button
                    type="button"
                    className="ask-panel__mini-btn"
                    aria-label={t.editQueued}
                    title={t.editQueued}
                    onClick={() => {
                      if (editingId !== null && queue.some(({ id }) => id === editingId) && !onUpdate(editingId, draft)) return;
                      setDraft(item.text);
                      edit(item.id);
                    }}
                  >
                    <Pencil size={12} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    className="ask-panel__mini-btn"
                    aria-label={t.cancelQueued}
                    title={t.cancelQueued}
                    onClick={() => onRemove(item.id)}
                  >
                    <X size={12} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
                  </button>
                </div>
              </>
            )}
          </div>
        );
      })}
    </div>
  );
}
