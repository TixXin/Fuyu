import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowUp, Mic, RotateCcw, Square, X } from "lucide-react";
import { todosV1 } from "@fuyu/plugin-services";
import { AiSourceBadge } from "../../components/ai-source/AiSourceBadge";
import { useErrorText, useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { isTooLong, MAX_QUESTION, noteFrom, questionOf, todoFrom, withPassage, withSpoken, type AskTurn } from "./conversation.ts";
import { AskQueueView } from "./AskQueueView";
import { AskFailureView, AskTurnView, type AnswerActions } from "./AskTurnView";
import { useAskConversation } from "./useAskConversation.ts";
import { useAskVoice } from "./useAskVoice.ts";
import "../../components/list/IslandList.css";
import "./AskPanel.css";
import { isImeKey } from "../../lib/imeKey";

const NOTE_MS = 2600;
const todos = windowServices.get(todosV1);

type AskPanelProps = {
  visible: boolean;
  openedAt: number;
  prefill: string;
  openTranslationSettings: () => void;
};

const isOff = (error: unknown) => (error as { code?: unknown } | null)?.code === "not-ready";

export function AskPanel({ visible, openedAt, prefill, openTranslationSettings }: AskPanelProps) {
  const t = useTranslation().ai.ask;
  const errorText = useErrorText();
  const [text, setText] = useState("");
  const [passage, setPassage] = useState("");
  const [note, setNote] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const threadRef = useRef<HTMLDivElement>(null);
  const noteTimer = useRef(0);
  const { turns, queue, trimmed, readiness, busy, ask, editTurn, updateQueued, editQueued, removeQueued, sendQueued, restart } = useAskConversation(visible);

  const flash = useCallback((message: string) => {
    window.clearTimeout(noteTimer.current);
    setNote(message);
    noteTimer.current = window.setTimeout(() => setNote(null), NOTE_MS);
  }, []);
  useEffect(() => () => window.clearTimeout(noteTimer.current), []);

  const send = useCallback((value: string) => {
    const outcome = ask(withPassage(value, passage).question);
    if (outcome === "sent" || outcome === "queued") {
      setText("");
      setPassage("");
    } else setText(value);
    if (outcome === "full") flash(t.queueFull);
    if (outcome === "long") flash(t.tooLong(MAX_QUESTION));
  }, [ask, flash, passage, t]);
  const fits = useCallback((value: string) => {
    if (isTooLong(value)) flash(t.tooLong(MAX_QUESTION));
    return !isTooLong(value);
  }, [flash, t]);
  const typed = useRef(text);
  typed.current = text;
  const sendSpoken = useCallback((spoken: string) => send(withSpoken(typed.current, spoken)), [send]);
  const voice = useAskVoice(visible, sendSpoken);

  useEffect(() => {
    if (!visible) {
      setText("");
      setPassage("");
      setNote(null);
      return;
    }
    const long = isTooLong(prefill);
    setText(long ? "" : prefill);
    setPassage(long ? questionOf(prefill) : "");
    inputRef.current?.focus();
    const frame = window.requestAnimationFrame(() => inputRef.current?.focus());
    return () => window.cancelAnimationFrame(frame);
  }, [visible, openedAt, prefill]);

  const lastAnswer = turns[turns.length - 1]?.answer;
  useEffect(() => {
    const thread = threadRef.current;
    if (thread) thread.scrollTop = thread.scrollHeight;
  }, [turns.length, lastAnswer]);

  const actions = useMemo<AnswerActions>(() => ({
    saveTodo: (turn: AskTurn) => {
      const todo = todoFrom(turn.answer);
      if (!todo) return;
      todos.add(todo).then(() => flash(t.savedTodo), (error: unknown) => flash(isOff(error) ? t.todosOff : errorText(error)));
    },
    saveNote: (turn: AskTurn) => {
      todos.setNote({ append: noteFrom(turn.question, turn.answer) }).then(() => flash(t.savedNote), (error: unknown) => flash(isOff(error) ? t.todosOff : errorText(error)));
    },
    copy: (turn: AskTurn) => {
      navigator.clipboard.writeText(turn.answer).then(() => flash(t.copied), (error: unknown) => flash(errorText(error)));
    },
    edit: (turnId: number, nextText: string) => fits(nextText) && editTurn(turnId, nextText),
  }), [editTurn, errorText, fits, flash, t]);
  const saveQueued = (id: number, value: string) => {
    if (fits(value)) updateQueued(id, value);
    return !isTooLong(value);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (isImeKey(event)) return;
    if (event.key === "Enter") {
      event.preventDefault();
      send(text);
    } else if (event.key === "Escape" && text) {
      event.preventDefault();
      setText("");
    }
  };

  const setupFailure = readiness && "failure" in readiness ? readiness.failure : readiness?.ready === false ? { kind: "notConfigured" as const } : null;
  const source = readiness && "ready" in readiness && readiness.ready ? readiness.local : null;
  const recording = voice.view?.kind === "recording";
  const voiceStatus = voice.view?.kind === "recording"
    ? t.listening
    : voice.view?.kind === "transcribing"
      ? t.transcribing
      : voice.view?.kind === "empty"
        ? t.heardNothing
        : voice.view?.kind === "error"
          ? errorText(voice.view.error)
          : null;
  const ready = text.trim() !== "" || passage !== "";
  const status = voiceStatus ?? note ?? (trimmed ? t.turnsTrimmed : null);

  return (
    <div className="island-list-page ask-panel">
      <label className="ask-panel__bar">
        {source !== null && <AiSourceBadge local={source} />}
        <input
          ref={inputRef}
          className="ask-panel__input"
          type="text"
          value={text}
          placeholder={busy ? t.queuePlaceholder : turns.length > 0 ? t.followUp : t.placeholder}
          aria-label={t.inputLabel}
          spellCheck={false}
          autoComplete="off"
          disabled={recording}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={onKeyDown}
        />
        {voice.available && (
          <button
            type="button"
            className={`ask-panel__icon${recording ? " ask-panel__icon--live" : ""}`}
            aria-label={recording ? t.voiceStop : t.voice}
            title={recording ? t.voiceStop : t.voice}
            aria-pressed={recording}
            disabled={busy || voice.view?.kind === "transcribing"}
            onClick={voice.toggle}
          >
            {recording ? <Square size={13} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" /> : <Mic size={14} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />}
          </button>
        )}
        {turns.length > 0 && !text && !passage ? (
          <button type="button" className="ask-panel__icon" aria-label={t.restart} title={t.restart} disabled={busy} onClick={() => { restart(); inputRef.current?.focus(); }}>
            <RotateCcw size={14} strokeWidth={1.9} absoluteStrokeWidth aria-hidden="true" />
          </button>
        ) : (
          <button type="button" className="ask-panel__icon ask-panel__icon--send" aria-label={busy ? t.queueSend : t.send} title={busy ? t.queueSend : t.send} disabled={!ready} onClick={() => send(text)}>
            <ArrowUp size={14} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
          </button>
        )}
      </label>
      {passage && (
        <div className="ask-panel__passage">
          <span className="ask-panel__passage-text">{t.passage(withPassage(text, passage).taken)}</span>
          <button type="button" className="ask-panel__mini-btn" aria-label={t.passageRemove} title={t.passageRemove} onClick={() => { setPassage(""); inputRef.current?.focus(); }}>
            <X size={12} strokeWidth={2} absoluteStrokeWidth aria-hidden="true" />
          </button>
        </div>
      )}
      {turns.length === 0 && setupFailure && <AskFailureView failure={setupFailure} openTranslationSettings={openTranslationSettings} />}
      {turns.length > 0 && (
        <div className="ask-panel__thread" ref={threadRef}>
          {turns.map((turn, index) => (
            <AskTurnView key={turn.id} turn={turn} last={index === turns.length - 1} actions={actions} openTranslationSettings={openTranslationSettings} />
          ))}
        </div>
      )}
      <AskQueueView queue={queue} busy={busy} onUpdate={saveQueued} onEdit={editQueued} onRemove={removeQueued} onSendNow={sendQueued} />
      {status && <p className="ask-panel__status" role="status">{status}</p>}
      <p className="ask-panel__hint">{t.hint}</p>
    </div>
  );
}
