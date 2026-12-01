import { Copy, NotebookPen, SquareCheck } from "lucide-react";
import { Markdown } from "../../components/markdown/Markdown";
import { useErrorText, useTranslation } from "../../i18n";
import { openAnswerLink } from "./api.ts";
import type { AskFailure, AskTurn } from "./conversation.ts";

const MARKDOWN_OPTIONS = { breaks: true, autolink: true } as const;

export type AnswerActions = {
  saveTodo: (turn: AskTurn) => void;
  saveNote: (turn: AskTurn) => void;
  copy: (turn: AskTurn) => void;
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
  return (
    <section className="ask-panel__turn" data-state={turn.state}>
      <p className="ask-panel__question">{turn.question}</p>
      {turn.state === "failed" && turn.failure ? (
        <AskFailureView failure={turn.failure} openTranslationSettings={openTranslationSettings} />
      ) : turn.answer ? (
        <div className="ask-panel__answer" aria-label={t.answer} aria-busy={turn.state === "asking"}>
          <Markdown text={turn.answer} onOpenLink={openAnswerLink} options={MARKDOWN_OPTIONS} />
        </div>
      ) : (
        <p className="ask-panel__thinking" role="status">{t.thinking}</p>
      )}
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
