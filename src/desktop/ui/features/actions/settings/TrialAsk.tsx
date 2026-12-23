import { useId, useState } from "react";
import type { ActionRunParams, ActionRunResult } from "@fuyu/plugin-services";
import { SettingsInput } from "../../../components/settings/SettingsInput";
import { useErrorText, useLocale, useTranslation } from "../../../i18n";
import { authorLine, draftOf, paramSpec, paramValuesOf, type ParamSpec } from "../island/runModel.ts";
import { actionsClient } from "./useActionList.ts";

type Extra = Pick<ActionRunParams, "params" | "confirmed" | "content">;

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

export function TrialAsk({ actionId, result, extra, onContinue }: { actionId: string; result: ActionRunResult; extra: Extra; onContinue: (extra: Extra) => void }) {
  const translation = useTranslation();
  const t = translation.settings.actions;
  const confirmText = translation.actions.confirm;
  const errorText = useErrorText();
  const { locale } = useLocale();
  const lang = locale === "en" ? "en" : "zh-CN";
  const base = useId();
  const [asked] = useState(() => (result.params ?? []).filter(isObject).map((param) => paramSpec({ ...param, value: param.value ?? param.default }, lang)).filter((field): field is ParamSpec => field !== null));
  const [draft, setDraft] = useState(() => draftOf(asked));
  const [bad, setBad] = useState<readonly string[]>([]);
  const [secrets, setSecrets] = useState<Record<string, string>>({});
  const [always, setAlways] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const set = (id: string, value: string | boolean) => {
    setDraft((now) => ({ ...now, [id]: value }));
    setBad((now) => now.filter((item) => item !== id));
  };

  if (result.state === "needs-params") {
    return (
      <form className="actions-trial__ask" data-ask="params" onSubmit={(event) => {
        event.preventDefault();
        const checked = paramValuesOf(asked, draft);
        setBad(checked.bad);
        if (checked.bad.length === 0) onContinue({ ...extra, params: { ...(extra.params ?? {}), ...checked.values } });
      }}>
        <span className="actions-trial__ask-title">{t.trialParams}</span>
        {asked.map(({ id, label, type, options }) => {
          const value = draft[id];
          if (type === "boolean") {
            return (
              <label key={id} className="actions-check">
                <input type="checkbox" checked={value === true} onChange={(event) => set(id, event.target.checked)} />
                <span>{label}</span>
              </label>
            );
          }
          if (type === "select") {
            return (
              <label key={id} className="actions-trial__param">
                <span>{label}</span>
                <select className="settings-input actions-trial__select" value={String(value)} onChange={(event) => set(id, event.target.value)}>
                  {options.map((option) => (
                    <option key={option} value={option}>
                      {option}
                    </option>
                  ))}
                </select>
              </label>
            );
          }
          const invalid = bad.includes(id);
          return (
            <label key={id} className="actions-trial__param" htmlFor={`${base}-${id}`}>
              <span>{label}</span>
              <SettingsInput id={`${base}-${id}`} value={String(value)} inputMode={type === "number" ? "decimal" : undefined} aria-invalid={invalid || undefined} onChange={(event) => set(id, event.target.value)} />
              {invalid ? <span className="actions-row__error" role="alert">{translation.actions.params.badNumber}</span> : null}
            </label>
          );
        })}
        <button className="actions-btn actions-btn--primary" type="submit">
          {t.trialContinue}
        </button>
      </form>
    );
  }

  if (result.state === "needs-secrets") {
    const names = result.secrets ?? [];
    return (
      <form className="actions-trial__ask" data-ask="secrets" onSubmit={(event) => {
        event.preventDefault();
        setError(null);
        const pending = names.filter((name) => secrets[name]).map((name) => actionsClient.setSecret({ id: actionId, name, value: secrets[name] }));
        void Promise.all(pending).then(() => onContinue(extra)).catch((failure: unknown) => setError(errorText(failure)));
      }}>
        <span className="actions-trial__ask-title">{t.trialSecrets}</span>
        {names.map((name) => (
          <label key={name} className="actions-trial__param" htmlFor={`${base}-secret-${name}`}>
            <span>{name}</span>
            <SettingsInput id={`${base}-secret-${name}`} type="password" autoComplete="off" placeholder={t.secretPlaceholder} value={secrets[name] ?? ""} onChange={(event) => setSecrets((now) => ({ ...now, [name]: event.target.value }))} />
          </label>
        ))}
        {error ? <span className="actions-row__error" role="alert">{error}</span> : null}
        <button className="actions-btn actions-btn--primary" type="submit" disabled={names.some((name) => !secrets[name])}>
          {t.trialContinue}
        </button>
      </form>
    );
  }

  const confirm = result.confirm;
  if (result.state !== "needs-confirm" || !confirm) return null;
  const author = authorLine(confirm, lang, confirmText);
  return (
    <div className="actions-trial__ask" data-ask="confirm">
      <span className="actions-trial__ask-title">{t.trialConfirm}</span>
      {author ? <span className="actions-summary__caption">{author}</span> : null}
      <ul className="actions-summary__list">
        {confirm.sentences.map((sentence, at) => (
          <li key={at}>{sentence[lang]}</li>
        ))}
      </ul>
      {confirm.commands.length > 0 ? (
        <>
          <span className="actions-summary__caption">{t.trialConfirmCommand}</span>
          <pre className="actions-summary__commands">{confirm.commands.join("\n")}</pre>
        </>
      ) : null}
      {confirm.risk === "high" ? (
        <label className="actions-check">
          <input type="checkbox" checked={always} onChange={(event) => setAlways(event.target.checked)} />
          <span>{t.trialAlways}</span>
        </label>
      ) : null}
      <button className="actions-btn actions-btn--primary" type="button" data-action="confirm" onClick={() => onContinue({ ...extra, confirmed: always ? "always" : true, content: confirm.content })}>
        {t.trialContinue}
      </button>
    </div>
  );
}
