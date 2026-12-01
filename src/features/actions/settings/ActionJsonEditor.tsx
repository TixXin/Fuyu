import { useId } from "react";
import { useTranslation } from "../../../i18n";

export function ActionJsonEditor({ text, error, readOnly, onChange }: { text: string; error: string | null; readOnly: boolean; onChange: (text: string) => void }) {
  const t = useTranslation().settings.actions;
  const id = useId();
  return (
    <div className="actions-json" data-invalid={error ? true : undefined}>
      <label className="actions-field__label" htmlFor={id}>
        {t.jsonHint}
      </label>
      <textarea id={id} className="settings-input settings-input--mono actions-json__text" spellCheck={false} rows={18} value={text} readOnly={readOnly} aria-invalid={error ? true : undefined} onChange={(event) => onChange(event.target.value)} />
      {error ? (
        <p className="actions-step__problems" role="alert">
          {t.jsonInvalid(error === "not-object" ? "{ … }" : error)}
        </p>
      ) : null}
    </div>
  );
}
