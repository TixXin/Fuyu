import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { ArrowUp, Copy, SquareCheck, X } from "lucide-react";
import { todosV1 } from "@fuyu/plugin-services";
import { AiSourceBadge } from "../../components/ai-source/AiSourceBadge";
import { Markdown } from "../../components/markdown/Markdown";
import { openAnswerLink } from "../../features/ask/api";
import { todoFrom, type AskFailure, type AskTurn } from "../../features/ask/conversation";
import { panelPlace, questionFor } from "../../features/screenshot/ask";
import type { Annotation } from "../../features/screenshot/annotations";
import type { PixelRect, Size } from "../../features/screenshot/selection";
import { windowServices } from "../../features/plugin-kernel/services";
import { openSettingsWindow } from "../settings/api";
import { hasLoadedI18n, preloadI18n, useErrorText, useLocale, useTranslation } from "../../i18n";
import { useScreenshotAsk, type AskStage } from "./useScreenshotAsk";
import "./ScreenshotAskPanel.css";
import { isImeKey } from "../../lib/imeKey";

const NOTE_MS = 2600;
const MARKDOWN_OPTIONS = { breaks: true, autolink: true } as const;
const todos = windowServices.get(todosV1);
const isOff = (error: unknown) => (error as { code?: unknown } | null)?.code === "not-ready";

type PanelProps = {
  area: PixelRect;
  view: Size;
  avoid: { left: number; top: number; right: number; bottom: number };
  picture: RefObject<HTMLCanvasElement | null>;
  selection: PixelRect;
  items: readonly Annotation[];
  onClose: () => void;
  onEndScreenshot: () => void;
};

export function ScreenshotAskPanel(props: PanelProps) {
  const { locale } = useLocale();
  const loaded = hasLoadedI18n(locale, "screenshot");
  useEffect(() => {
    if (!loaded) void preloadI18n(locale, "screenshot");
  }, [loaded, locale]);
  const place = panelPlace(props.area, props.view, props.avoid);
  return (
    <section
      className="screenshot-ask"
      style={{ left: place.left, top: place.top, width: place.width, maxHeight: place.maxHeight }}
      onPointerDown={(event) => event.stopPropagation()}
      onPointerUp={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      onContextMenu={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape") props.onClose();
      }}
    >
      {loaded ? <AskBody {...props} /> : <AskHead onClose={props.onClose} local={null} />}
    </section>
  );
}

function AskHead({ local, onClose }: { local: boolean | null; onClose: () => void }) {
  const t = useTranslation().screenshot.ask;
  return (
    <header className="screenshot-ask__head">
      <span className="screenshot-ask__title">{t.title}</span>
      {local !== null && <AiSourceBadge local={local} />}
      <button type="button" className="screenshot-ask__icon" aria-label={t.close} title={t.close} onClick={onClose}>
        <X size={14} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
      </button>
    </header>
  );
}

function FailureLine({ failure, onEndScreenshot }: { failure: AskFailure; onEndScreenshot: () => void }) {
  const t = useTranslation().screenshot.ask;
  const errorText = useErrorText();
  if (failure.kind === "notConfigured") {
    return (
      <div className="screenshot-ask__failure screenshot-ask__failure--setup" role="alert">
        <span>{t.notConfigured}</span>
        <button type="button" className="screenshot-ask__link" onClick={() => { openSettingsWindow("aiServices"); onEndScreenshot(); }}>{t.openSettings}</button>
      </div>
    );
  }
  return <div className="screenshot-ask__failure" role="alert">{failure.kind === "aiOff" ? t.aiOff : errorText(failure.error)}</div>;
}

function StageView({ stage, allowImage, textOnly, onEndScreenshot }: { stage: AskStage; allowImage: () => void; textOnly: () => void; onEndScreenshot: () => void }) {
  const all = useTranslation();
  const t = all.screenshot.ask;
  const errorText = useErrorText();
  if (stage.kind === "checking" || stage.kind === "reading") return <p className="screenshot-ask__status" role="status">{stage.kind === "checking" ? t.checking : t.reading}</p>;
  if (stage.kind === "setup") return <FailureLine failure={stage.failure} onEndScreenshot={onEndScreenshot} />;
  if (stage.kind === "nothing") return <p className="screenshot-ask__failure" role="alert">{t.nothing}</p>;
  if (stage.kind === "unreadable") return <p className="screenshot-ask__failure" role="alert">{`${t.unreadable}: ${errorText(stage.error)}`}</p>;
  if (stage.kind === "consent") {
    const names = all.translator.providers as Record<string, string>;
    const service = stage.host ?? names[stage.engine] ?? stage.engine;
    return (
      <div className="screenshot-ask__consent" role="alertdialog" aria-label={t.consentTitle(service)}>
        <strong>{t.consentTitle(service)}</strong>
        <p>{t.consentBody}</p>
        <div className="screenshot-ask__row">
          <button type="button" className="screenshot-ask__button screenshot-ask__button--primary" onClick={allowImage}>{t.consentAllow}</button>
          <button type="button" className="screenshot-ask__button" onClick={textOnly}>{t.consentTextOnly}</button>
        </div>
      </div>
    );
  }
  return <p className="screenshot-ask__source">{stage.source.kind === "image" ? t.sentImage : t.sentText(stage.source.text.length)}</p>;
}

function TurnView({ turn, last, onCopy, onTodo, onEndScreenshot }: { turn: AskTurn; last: boolean; onEndScreenshot: () => void; onCopy: (turn: AskTurn) => void; onTodo: (turn: AskTurn) => void }) {
  const t = useTranslation().screenshot.ask;
  return (
    <div className="screenshot-ask__turn" data-state={turn.state}>
      <p className="screenshot-ask__question">{turn.question}</p>
      {turn.answer && (
        <div className="screenshot-ask__answer" aria-busy={turn.state === "asking"}>
          <Markdown text={turn.answer} onOpenLink={openAnswerLink} options={MARKDOWN_OPTIONS} />
        </div>
      )}
      {turn.state === "asking" && !turn.answer && <p className="screenshot-ask__status" role="status">{t.thinking}</p>}
      {turn.state === "failed" && turn.failure && <FailureLine failure={turn.failure} onEndScreenshot={onEndScreenshot} />}
      {turn.state === "done" && last && (
        <div className="screenshot-ask__row">
          <button type="button" className="screenshot-ask__button" onClick={() => onCopy(turn)}>
            <Copy size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            {t.copy}
          </button>
          <button type="button" className="screenshot-ask__button" onClick={() => onTodo(turn)}>
            <SquareCheck size={13} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
            {t.saveTodo}
          </button>
        </div>
      )}
    </div>
  );
}

function AskBody({ picture, selection, items, onClose, onEndScreenshot }: PanelProps) {
  const t = useTranslation().screenshot.ask;
  const errorText = useErrorText();
  const { stage, turns, local, busy, ask, allowImage, textOnly } = useScreenshotAsk(picture, selection, items);
  const [text, setText] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const noteTimer = useRef(0);
  const input = useRef<HTMLTextAreaElement>(null);
  const thread = useRef<HTMLDivElement>(null);
  const ready = stage.kind === "ready";

  const flash = useCallback((message: string) => {
    window.clearTimeout(noteTimer.current);
    setNote(message);
    noteTimer.current = window.setTimeout(() => setNote(null), NOTE_MS);
  }, []);
  useEffect(() => () => window.clearTimeout(noteTimer.current), []);
  useEffect(() => {
    if (ready) input.current?.focus();
  }, [ready]);
  const lastAnswer = turns[turns.length - 1]?.answer;
  useEffect(() => {
    if (thread.current) thread.current.scrollTop = thread.current.scrollHeight;
  }, [turns.length, lastAnswer]);

  const send = () => {
    if (ask(questionFor(text, turns.length === 0 ? t.defaultQuestion : ""))) setText("");
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (isImeKey(event) || event.key !== "Enter" || event.shiftKey) return;
    event.preventDefault();
    send();
  };
  const copy = (turn: AskTurn) => {
    navigator.clipboard.writeText(turn.answer).then(() => flash(t.copied), (error: unknown) => flash(errorText(error)));
  };
  const saveTodo = (turn: AskTurn) => {
    const todo = todoFrom(turn.answer);
    if (todo) todos.add(todo).then(() => flash(t.savedTodo), (error: unknown) => flash(isOff(error) ? t.todosOff : errorText(error)));
  };

  return (
    <>
      <AskHead local={local} onClose={onClose} />
      {turns.length === 0 && <StageView stage={stage} allowImage={allowImage} textOnly={textOnly} onEndScreenshot={onEndScreenshot} />}
      {turns.length > 0 && (
        <div className="screenshot-ask__thread" ref={thread}>
          {turns.map((turn, index) => <TurnView key={turn.id} turn={turn} last={index === turns.length - 1} onCopy={copy} onTodo={saveTodo} onEndScreenshot={onEndScreenshot} />)}
        </div>
      )}
      {ready && turns.length === 0 && (
        <div className="screenshot-ask__presets">
          {(["table", "latex"] as const).map((preset) => (
            <button key={preset} type="button" className="screenshot-ask__preset" disabled={busy} onClick={() => ask(t.presets[preset].question)}>
              {t.presets[preset].label}
            </button>
          ))}
        </div>
      )}
      {ready && (
        <label className="screenshot-ask__bar">
          <textarea
            ref={input}
            className="screenshot-ask__input"
            rows={1}
            value={text}
            placeholder={turns.length > 0 ? t.followUp : t.placeholder}
            aria-label={t.title}
            spellCheck={false}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={onKeyDown}
          />
          <button type="button" className="screenshot-ask__icon screenshot-ask__icon--send" aria-label={t.send} title={t.send} disabled={busy || (turns.length > 0 && !text.trim())} onClick={send}>
            <ArrowUp size={14} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
          </button>
        </label>
      )}
      {note && <p className="screenshot-ask__note" role="status">{note}</p>}
    </>
  );
}
