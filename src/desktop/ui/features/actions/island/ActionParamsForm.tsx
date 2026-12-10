import { useState, type FormEvent } from "react";
import { useTranslation } from "../../../i18n";
import { draftOf, paramValuesOf, type ParamSpec, type ParamValues } from "./runModel.ts";

type ActionParamsFormProps = {
  title: string;
  fields: readonly ParamSpec[];
  submitting: boolean;
  onSubmit: (values: ParamValues) => void;
  onCancel: () => void;
};

export function ActionParamsForm({ title, fields, submitting, onSubmit, onCancel }: ActionParamsFormProps) {
  const t = useTranslation().actions;
  const [draft, setDraft] = useState(() => draftOf(fields));
  const [bad, setBad] = useState<string[]>([]);
  const set = (id: string, value: string | boolean) => {
    setDraft((now) => ({ ...now, [id]: value }));
    setBad((now) => now.filter((item) => item !== id));
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const checked = paramValuesOf(fields, draft);
    setBad(checked.bad);
    if (checked.bad.length === 0) onSubmit(checked.values);
  };
  return (
    <form className="action-prompt" data-kind="params" onSubmit={submit} aria-label={t.params.title(title)}>
      <h3 className="action-prompt__title">{t.params.title(title)}</h3>
      <div className="action-prompt__fields">
        {fields.map((field, index) => {
          const fieldId = `action-param-${field.id}`;
          const value = draft[field.id];
          const invalid = bad.includes(field.id);
          return (
            <label key={field.id} className="action-prompt__field" htmlFor={fieldId} data-type={field.type}>
              <span className="action-prompt__label">{field.label}</span>
              {field.type === "boolean" ? (
                <span className="action-prompt__check">
                  <input id={fieldId} type="checkbox" checked={value === true} onChange={(event) => set(field.id, event.target.checked)} />
                  <span>{t.params.on}</span>
                </span>
              ) : field.type === "select" ? (
                <select id={fieldId} className="action-prompt__input" value={String(value)} onChange={(event) => set(field.id, event.target.value)}>
                  {field.options.map((option) => <option key={option} value={option}>{option}</option>)}
                </select>
              ) : (
                <input
                  id={fieldId}
                  className="action-prompt__input"
                  type="text"
                  inputMode={field.type === "number" ? "decimal" : undefined}
                  value={String(value ?? "")}
                  aria-invalid={invalid || undefined}
                  autoFocus={index === 0}
                  spellCheck={false}
                  onChange={(event) => set(field.id, event.target.value)}
                />
              )}
              {invalid && <span className="action-prompt__error" role="alert">{t.params.badNumber}</span>}
            </label>
          );
        })}
      </div>
      <div className="action-prompt__buttons">
        <button type="button" className="action-prompt__button" onClick={onCancel}>{t.cancel}</button>
        <button type="submit" className="action-prompt__button action-prompt__button--primary" disabled={submitting}>{t.params.submit}</button>
      </div>
    </form>
  );
}
