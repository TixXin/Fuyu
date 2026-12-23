import { useState, type KeyboardEvent } from "react";
import { Copy, NotebookPen, Pencil, SquareCheck } from "lucide-react";
import { Markdown } from "../../components/markdown/Markdown";
import { useErrorText, useTranslation } from "../../i18n";
import { openAnswerLink } from "./api.ts";
import type { AskFailure, AskTurn } from "./conversation.ts";
import { isImeKey } from "../../lib/imeKey";

const MARKDOWN_OPTIONS = { breaks: true, autolink: true } as const;

export type AnswerActions = {
  saveTodo: (turn: AskTurn) => void;
  saveNote: (turn: AskTurn) => void;
  copy: (turn: AskTurn) => void;
  edit: (turnId: number, text: string) => boolean;
};

export function AskFailureView({ failure, openTranslationSettings }: { failure: AskFailure; openTranslationSettings: () => void }) {
  const t = useTranslation().ai.ask;
  const errorText = useErrorText();
  if (failure.kind === "notConfigured") {
    return (
      <div className="ask-panel__failure ask-panel__failure--setup" role="alert">
        <span>{t.notConfigured}</span>
        <button type="button" className="ask-panel__link" onClick={openTranslationSettings}>{t.openSettings}</button>
      </div>
    );
  }
  const text = failure.kind === "aiOff" ? t.aiOff : errorText(failure.error);
  return <div className="ask-panel__failure" role="alert">{text}</div>;
}

export function AskTurnView({ turn, last, actions, openTranslationSettings }: {
  turn: AskTurn;
  last: boolean;
  actions: AnswerActions;
  openTranslationSettings: () => void;
}) {
  const t = useTranslation().ai.ask;
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(turn.question);

  const commit = () => {
    const trimmed = draft.trim();
    if (trimmed && actions.edit(turn.id, trimmed)) setEditing(false);
  };

  const onEditKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (isImeKey(event)) return;
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setEditing(false);
    }
  };

  return (
    <section className="ask-panel__turn" data-state={turn.state}>
      {editing ? (
        <div className="ask-panel__edit ask-panel__edit--turn">
          <input
            className="ask-panel__edit-input"
            type="text"
            value={draft}
            aria-label={t.editQuestion}
            autoFocus
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={onEditKey}
          />
          <button type="button" className="ask-panel__edit-btn ask-panel__edit-btn--primary" disabled={!draft.trim()} onClick={commit}>
            {t.resend}
          </button>
          <button type="button" className="ask-panel__edit-btn" onClick={() => setEditing(false)}>
            {t.cancel}
          </button>
        </div>
      ) : (
        <div className="ask-panel__question-row">
          <button
            type="button"
            className="ask-panel__mini-btn ask-panel__question-edit"
            aria-label={t.editQuestion}
            title={t.editQuestion}
            onClick={() => {
              setDraft(turn.question);
              setEditing(true);
            }}
          >
            <Pencil size={12} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
          </button>
          <p className="ask-panel__question">{turn.question}</p>
        </div>
      )}
      {turn.answer && (
        <div className="ask-panel__answer" aria-label={t.answer} aria-busy={turn.state === "asking"}>
          <Markdown text={turn.answer} onOpenLink={openAnswerLink} options={MARKDOWN_OPTIONS} />
        </div>
      )}
      {turn.state === "asking" && !turn.answer && <p className="ask-panel__thinking" role="status">{t.thinking}</p>}
      {turn.state === "failed" && turn.failure && <AskFailureView failure={turn.failure} openTranslationSettings={openTranslationSettings} />}
      {turn.state === "done" && last && (
        <div className="ask-panel__actions">
          <button type="button" className="ask-panel__action" onClick={() => actions.saveTodo(turn)}>
            <SquareCheck size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            <span>{t.saveTodo}</span>
          </button>
          <button type="button" className="ask-panel__action" onClick={() => actions.saveNote(turn)}>
            <NotebookPen size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            <span>{t.saveNote}</span>
          </button>
          <button type="button" className="ask-panel__action" onClick={() => actions.copy(turn)}>
            <Copy size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            <span>{t.copy}</span>
          </button>
        </div>
      )}
    </section>
  );
}
