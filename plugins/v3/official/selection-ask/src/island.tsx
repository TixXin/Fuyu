import type { Context } from "@fuyu/plugin-base";
import { useEffect, useState, useSyncExternalStore, type FormEvent } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { EMPTY_STATE, METHODS, PRESET_MODES, TOPICS, type AskMode, type AskState } from "./model.ts";
import { PAGE_TITLE, text } from "./text.ts";
import "./styles.css";

function AskIcon({ size = 16, strokeWidth = 2 }: { size?: number | string; strokeWidth?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={strokeWidth} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5 3a2 2 0 0 0-2 2" />
      <path d="M19 3a2 2 0 0 1 2 2" />
      <path d="M21 19a2 2 0 0 1-2 2" />
      <path d="M5 21a2 2 0 0 1-2-2" />
      <path d="M9 3h1M14 3h1M9 21h1M14 21h1M3 9v1M21 9v1M3 14v1M21 14v1" />
      <path d="M7 8h8M7 12h10M7 16h6" />
    </svg>
  );
}

function useAskState(ctx: Context): [AskState, (mode: AskMode, question?: string) => void] {
  const [state, setState] = useState<AskState>(EMPTY_STATE);
  useEffect(() => {
    const apply = (next: AskState) => setState((prev) => (next.updatedAt >= prev.updatedAt ? next : prev));
    const off = ctx.host.on(TOPICS.state, apply);
    ctx.host.call<AskState>(METHODS.getState).then(apply, () => undefined);
    return () => {
      void off();
    };
  }, [ctx]);
  const ask = (mode: AskMode, question = "") => {
    ctx.host.call<AskState>(METHODS.ask, { mode, question }).then((next) => setState(next), () => undefined);
  };
  return [state, ask];
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function SelectionAskPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const [state, ask] = useAskState(ctx);
    const [question, setQuestion] = useState("");
    const [copiedAnswer, setCopiedAnswer] = useState<string | null>(null);
    const busy = state.status === "reading" || state.status === "asking";

    const submit = (event: FormEvent) => {
      event.preventDefault();
      if (!question.trim() || busy) return;
      ask("custom", question);
      setQuestion("");
    };

    const copy = () => {
      const { answer } = state;
      void navigator.clipboard?.writeText(answer).then(() => setCopiedAnswer(answer), () => undefined);
    };

    const meta = [state.app ? text.from(state.app) : null, state.source ? text.sources[state.source] : null].filter(Boolean).join(" · ");

    return (
      <div className="fuyu-selask">
        {state.selection ? (
          <>
            <div className="fuyu-selask__quote-wrap">
              <blockquote className="fuyu-selask__quote">{state.selection}</blockquote>
              {meta ? <p className="fuyu-selask__meta">{meta}</p> : null}
              {state.truncated ? <p className="fuyu-selask__meta">{text.truncated}</p> : null}
            </div>
            <div className="fuyu-selask__modes" role="group" aria-label={text.title}>
              {PRESET_MODES.map((mode) => (
                <button
                  key={mode}
                  type="button"
                  className="fuyu-selask__mode"
                  aria-pressed={state.mode === mode}
                  disabled={busy}
                  onClick={() => ask(mode)}
                >
                  {text.modes[mode]}
                </button>
              ))}
            </div>
            <form className="fuyu-selask__form" onSubmit={submit}>
              <input
                className="fuyu-selask__input"
                value={question}
                maxLength={500}
                placeholder={text.questionPlaceholder}
                aria-label={text.questionPlaceholder}
                onChange={(event) => setQuestion(event.target.value)}
              />
              <button type="submit" className="fuyu-selask__mode" disabled={busy || !question.trim()}>
                {text.send}
              </button>
            </form>
          </>
        ) : null}

        <div className="fuyu-selask__answer" aria-live="polite">
          {state.status === "idle" ? <p className="fuyu-selask__hint">{text.idleHint}</p> : null}
          {state.status === "reading" ? <p className="fuyu-selask__hint">{text.reading}</p> : null}
          {state.status === "asking" && !state.answer ? <p className="fuyu-selask__hint">{text.asking}</p> : null}
          {state.answer ? <p className="fuyu-selask__text">{state.answer}</p> : null}
          {state.status === "error" && state.problem ? (
            <p className="fuyu-selask__problem">
              {text.problems[state.problem]}
              {state.problem === "failed" && state.detail ? ` ${state.detail}` : null}
            </p>
          ) : null}
        </div>

        {state.status === "done" && state.answer ? (
          <div className="fuyu-selask__footer">
            <button type="button" className="fuyu-selask__mode" onClick={copy}>
              {copiedAnswer === state.answer ? text.copied : text.copy}
            </button>
          </div>
        ) : null}
      </div>
    );
  }

  ctx.slots.add("island.page/v1", {
    id: "@fuyu/selection-ask",
    title: PAGE_TITLE,
    component: SelectionAskPage,
    icon: AskIcon,
  });
}
