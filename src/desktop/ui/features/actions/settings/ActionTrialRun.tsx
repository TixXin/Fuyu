import { useEffect, useId, useRef, useState } from "react";
import { Check, CircleDashed, LoaderCircle, Play, Square, X } from "lucide-react";
import type { ActionRunParams } from "@fuyu/plugin-services";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import type { DraftStep } from "./draft.ts";
import { TrialAsk } from "./TrialAsk";
import { useActionTrial } from "./useActionTrial.ts";

type Extra = Pick<ActionRunParams, "params" | "confirmed" | "content">;
const OUTPUT_LIMIT = 4000;
const clip = (text: string) => (text.length > OUTPUT_LIMIT ? `${text.slice(0, OUTPUT_LIMIT)}…` : text);

export function ActionTrialRun({
  actionId,
  steps,
  needsInput,
  blocked,
  focus,
  prepare,
}: {
  actionId: string;
  steps: readonly DraftStep[];
  needsInput: boolean;
  blocked: string | null;
  focus: boolean;
  prepare: () => Promise<boolean>;
}) {
  const t = useTranslation().settings.actions;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const inputId = useId();
  const section = useRef<HTMLDivElement>(null);
  const [input, setInput] = useState("");
  const [extra, setExtra] = useState<Extra>({});
  const trial = useActionTrial(actionId);
  const { state } = trial;
  const running = state.phase === "running";

  useEffect(() => {
    if (!focus) return;
    section.current?.scrollIntoView({ block: "start" });
    section.current?.querySelector<HTMLElement>("textarea, button")?.focus();
  }, [focus]);

  const start = async (next: Extra) => {
    setExtra(next);
    if (await prepare()) trial.run(input, next);
  };

  const result = state.phase === "finished" ? state.result : null;
  const traced = new Map((result?.trace ?? []).map((item) => [item.step, item]));
  const typeName = (type: string) => (type in t.steps ? t.steps[type as keyof typeof t.steps] : type);
  const statusOf = (number: number) => {
    if (state.phase === "running") return number < state.step ? "ok" : number === state.step ? "running" : "waiting";
    const item = traced.get(number);
    if (item) return item.ok ? "ok" : "failed";
    return "waiting";
  };
  const showProgress = running || (result !== null && (result.trace?.length ?? 0) > 0);

  return (
    <div ref={section} className="actions-trial" data-trial={state.phase === "finished" ? state.result.state : state.phase}>
      <SettingsGroup title={t.trialTitle} plain footer={t.trialHint}>
        <div className="actions-trial__body">
          {needsInput ? (
            <label className="actions-field actions-field--wide" htmlFor={inputId}>
              <span className="actions-field__label">{t.trialInput}</span>
              <textarea id={inputId} className="settings-input actions-field__input actions-field__input--area" rows={2} value={input} placeholder="tauri" onChange={(event) => setInput(event.target.value)} />
            </label>
          ) : null}
          <div className="actions-trial__bar">
            {running ? (
              <button className="actions-btn" type="button" data-action="cancel" onClick={trial.cancel}>
                <Square size={12} strokeWidth={2.4} aria-hidden="true" />
                {t.trialCancel}
              </button>
            ) : (
              <button className="actions-btn actions-btn--primary" type="button" data-action="trial" disabled={blocked !== null || (needsInput && input.trim() === "")} title={blocked ?? undefined} onClick={() => void start({})}>
                <Play size={12} strokeWidth={2.4} aria-hidden="true" />
                {t.trialRun}
              </button>
            )}
            <span className="actions-trial__status" role="status">
              {running ? t.trialRunning(state.step) : blocked ?? (result?.state === "done" ? t.trialDone : result?.state === "canceled" ? t.trialCanceled : "")}
            </span>
          </div>
          {showProgress ? (
            <ol className="actions-trial__steps">
              {steps.map((step, index) => {
                const number = index + 1;
                const status = statusOf(number);
                const output = traced.get(number)?.output ?? null;
                return (
                  <li key={index} className={`actions-trial__step actions-trial__step--${status}`} data-status={status}>
                    <span className="actions-trial__icon" aria-hidden="true">
                      {status === "ok" ? <Check size={13} strokeWidth={2.4} /> : status === "failed" ? <X size={13} strokeWidth={2.4} /> : status === "running" ? <LoaderCircle size={13} strokeWidth={2.4} /> : <CircleDashed size={13} strokeWidth={2.2} />}
                    </span>
                    <span className="actions-trial__label">
                      {t.stepNumber(number)} · {typeName(step.type)}
                      {traced.get(number) ? <span className="actions-trial__ms"> · {traced.get(number)?.ms} ms</span> : null}
                    </span>
                    {status === "ok" && traced.has(number) ? output === null ? <span className="actions-trial__none">{t.trialNoOutput}</span> : <pre className="actions-trial__output">{clip(output)}</pre> : null}
                  </li>
                );
              })}
            </ol>
          ) : null}
          {result && (result.state === "needs-params" || result.state === "needs-secrets" || result.state === "needs-confirm") ? (
            <TrialAsk key={result.runId} actionId={actionId} result={result} extra={extra} onContinue={(next) => void start(next)} />
          ) : null}
          {result?.state === "failed" && result.error ? (
            <p className="actions-trial__error" role="alert">
              {t.trialFailed(result.error.step, typeName(result.error.type), result.error.message)}
            </p>
          ) : null}
          {result && result.shown.length > 0 ? (
            <div className="actions-trial__shown">
              <span className="actions-summary__caption">{t.trialShown}</span>
              {result.shown.map((item, at) => (
                <pre key={at} className="actions-trial__output">
                  {clip(item.text[lang])}
                </pre>
              ))}
            </div>
          ) : null}
          {result?.ai ? <span className="actions-tag">{result.ai.local ? t.trialAiLocal : t.trialAiCloud}</span> : null}
          {state.phase === "error" ? (
            <p className="actions-trial__error" role="alert">
              {errorText(state.failure)}
            </p>
          ) : null}
        </div>
      </SettingsGroup>
    </div>
  );
}
